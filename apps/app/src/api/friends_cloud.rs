//! Cloud presence and 1-click chat for Kumo app friends, backed by a free
//! public MQTT broker over WebSocket. No room codes, IP addresses or UPnP:
//! every running launcher publishes its online status under its Minecraft
//! nickname and exchanges DMs through the same broker.

use std::collections::{HashMap, VecDeque};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use anyhow::{anyhow, Context};
use async_tungstenite::tungstenite::client::IntoClientRequest;
use async_tungstenite::tungstenite::http::header::SEC_WEBSOCKET_PROTOCOL;
use async_tungstenite::tungstenite::http::HeaderValue;
use async_tungstenite::tungstenite::Message;
use futures_util::StreamExt;
use serde::Serialize;
use serde_json::{json, Value};
use tauri::{AppHandle, Emitter};
use tokio::sync::mpsc;
use uuid::Uuid;

use super::friends_local::{self, BuildManifest, ServerSyncEntry};
use crate::api::Result;

pub const CLOUD_EVENT: &str = "friends://cloud-event";

const BROKER_URL: &str = "wss://broker.emqx.io:8084/mqtt";
const TOPIC_ROOT: &str = "kumoapp/v1";
const PRESENCE_TTL: Duration = Duration::from_secs(50);
const HEARTBEAT: Duration = Duration::from_secs(15);
const PING_EVERY: Duration = Duration::from_secs(25);
const HISTORY_LIMIT: usize = 150;

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CloudStatus {
    pub nickname: Option<String>,
    pub connected: bool,
}

#[derive(Clone, Debug)]
pub struct CloudPresence {
    pub name: String,
    pub instance: String,
    pub started_at: u64,
    pub seen_at: Instant,
}

struct CloudState {
    connected: bool,
    nickname: Option<String>,
    outbound: Option<mpsc::UnboundedSender<Vec<u8>>>,
    presence: HashMap<String, CloudPresence>,
    history: HashMap<String, VecDeque<Value>>,
}

static CLOUD: OnceLock<Mutex<CloudState>> = OnceLock::new();

fn cloud() -> &'static Mutex<CloudState> {
    CLOUD.get_or_init(|| {
        Mutex::new(CloudState {
            connected: false,
            nickname: None,
            outbound: None,
            presence: HashMap::new(),
            history: HashMap::new(),
        })
    })
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

fn presence_topic(nickname: &str) -> String {
    format!("{TOPIC_ROOT}/presence/{}", nickname.trim().to_lowercase())
}

fn dm_topic(nickname: &str) -> String {
    format!("{TOPIC_ROOT}/dm/{}", nickname.trim().to_lowercase())
}

fn key_of(nickname: &str) -> String {
    nickname.trim().to_lowercase()
}

/// Live cloud presence of friends, dropping stale heartbeats.
pub fn presence_snapshot() -> HashMap<String, CloudPresence> {
    let mut state = cloud().lock().unwrap();
    let now = Instant::now();
    state
        .presence
        .retain(|_, presence| now.duration_since(presence.seen_at) < PRESENCE_TTL);
    state.presence.clone()
}

async fn current_nickname() -> Option<String> {
    let users = theseus::minecraft_auth::users().await.ok()?;
    users
        .into_iter()
        .find(|user| user.active)
        .map(|user| user.offline_profile.name.trim().to_string())
        .filter(|name| !name.is_empty())
}

/// `(instance_id, instance_name)` of the most recently played build.
async fn latest_instance() -> Option<(String, String)> {
    theseus::instance::list()
        .await
        .ok()?
        .into_iter()
        .max_by_key(|meta| meta.instance.last_played)
        .map(|meta| (meta.instance.id.clone(), meta.instance.name.clone()))
}

fn publish_bytes(topic: &str, payload: &[u8], retain: bool) -> Vec<u8> {
    let mut body = mqtt_string(topic);
    body.extend_from_slice(payload);
    packet(0x30 | u8::from(retain), &body)
}

fn publish_value(topic: &str, value: &Value, retain: bool) -> Vec<u8> {
    publish_bytes(topic, value.to_string().as_bytes(), retain)
}

fn push_history(state: &mut CloudState, key: &str, entry: Value) {
    let queue = state.history.entry(key.to_string()).or_default();
    queue.push_back(entry);
    while queue.len() > HISTORY_LIMIT {
        queue.pop_front();
    }
}

fn queue_outbound(state: &mut CloudState, bytes: Vec<u8>) -> Result<()> {
    let Some(sender) = state.outbound.clone() else {
        return Err(anyhow!(
            "Немає з'єднання з хмарою Kumo. Перевірте інтернет і спробуйте ще раз."
        )
        .into());
    };
    sender
        .send(bytes)
        .map_err(|_| anyhow!("Немає з'єднання з хмарою Kumo. Спробуйте ще раз.").into())
}

fn emit<R: tauri::Runtime>(app: &AppHandle<R>, payload: Value) {
    let _ = app.emit(CLOUD_EVENT, payload);
}

// --- Minimal MQTT 3.1.1 packet codec -------------------------------------

fn encode_remaining_len(mut len: usize) -> Vec<u8> {
    let mut out = Vec::new();
    loop {
        let mut byte = (len % 128) as u8;
        len /= 128;
        if len > 0 {
            byte |= 0x80;
        }
        out.push(byte);
        if len == 0 {
            break;
        }
    }
    out
}

fn mqtt_string(text: &str) -> Vec<u8> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(2 + bytes.len());
    out.extend_from_slice(&(bytes.len() as u16).to_be_bytes());
    out.extend_from_slice(bytes);
    out
}

fn packet(header: u8, body: &[u8]) -> Vec<u8> {
    let mut out = vec![header];
    out.extend_from_slice(&encode_remaining_len(body.len()));
    out.extend_from_slice(body);
    out
}

fn connect_packet(client_id: &str, will_topic: &str, will_payload: &[u8]) -> Vec<u8> {
    let mut body = mqtt_string("MQTT");
    body.push(4); // protocol level 3.1.1
    // clean session | will flag | will retain (keep the offline LWT retained)
    body.push(0x02 | 0x04 | 0x10);
    body.extend_from_slice(&60u16.to_be_bytes());
    body.extend_from_slice(&mqtt_string(client_id));
    body.extend_from_slice(&mqtt_string(will_topic));
    body.extend_from_slice(&(will_payload.len() as u16).to_be_bytes());
    body.extend_from_slice(will_payload);
    packet(0x10, &body)
}

fn subscribe_packet(packet_id: u16, topics: &[String]) -> Vec<u8> {
    let mut body = packet_id.to_be_bytes().to_vec();
    for topic in topics {
        body.extend_from_slice(&mqtt_string(topic));
        body.push(0); // QoS 0
    }
    packet(0x82, &body)
}

/// Extracts complete MQTT packets from the accumulated WebSocket buffer.
fn drain_packets(buffer: &mut Vec<u8>) -> Vec<Vec<u8>> {
    let mut packets = Vec::new();
    loop {
        if buffer.len() < 2 {
            break;
        }
        let mut remaining = 0usize;
        let mut shift = 0u32;
        let mut index = 1usize;
        let mut complete = false;
        while index < buffer.len() && shift <= 21 {
            let byte = buffer[index];
            remaining |= ((byte & 0x7F) as usize) << shift;
            index += 1;
            if byte & 0x80 == 0 {
                complete = true;
                break;
            }
            shift += 7;
        }
        if !complete || buffer.len() < index + remaining {
            break;
        }
        packets.push(buffer[..index + remaining].to_vec());
        buffer.drain(..index + remaining);
    }
    packets
}

fn handle_publish<R: tauri::Runtime>(app: &AppHandle<R>, self_lower: &str, data: &[u8]) {
    if data.len() < 2 {
        return;
    }
    let qos = (data[0] >> 1) & 0x03;
    let mut index = 1usize;
    while index < data.len() && data[index] & 0x80 != 0 {
        index += 1;
    }
    index += 1;
    if index + 2 > data.len() {
        return;
    }
    let topic_len = u16::from_be_bytes([data[index], data[index + 1]]) as usize;
    index += 2;
    if index + topic_len > data.len() {
        return;
    }
    let topic = String::from_utf8_lossy(&data[index..index + topic_len]).to_string();
    index += topic_len;
    if qos > 0 {
        index += 2;
    }
    if index > data.len() {
        return;
    }
    let payload = &data[index..];

    if let Some(suffix) = topic.strip_prefix(&format!("{TOPIC_ROOT}/presence/")) {
        if suffix.eq_ignore_ascii_case(self_lower) {
            return;
        }
        let key = key_of(suffix);
        if payload.is_empty() {
            let removed = cloud().lock().unwrap().presence.remove(&key).is_some();
            if removed {
                emit(app, json!({ "kind": "presence" }));
            }
            return;
        }
        let Ok(value) = serde_json::from_slice::<Value>(payload) else {
            return;
        };
        let name = value
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or(suffix)
            .to_string();
        if key_of(&name) == self_lower {
            return;
        }
        let online = value
            .get("online")
            .and_then(Value::as_bool)
            .unwrap_or(true);
        if !online {
            let removed = cloud().lock().unwrap().presence.remove(&key).is_some();
            if removed {
                emit(app, json!({ "kind": "presence" }));
            }
            return;
        }
        let instance = value
            .get("instance")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        let started_at = value
            .get("startedAt")
            .and_then(Value::as_u64)
            .unwrap_or_else(now_secs);
        let mut state = cloud().lock().unwrap();
        let changed = match state.presence.get(&key) {
            Some(previous) => previous.instance != instance || previous.name != name,
            None => true,
        };
        state.presence.insert(
            key,
            CloudPresence {
                name,
                instance,
                started_at,
                seen_at: Instant::now(),
            },
        );
        drop(state);
        if changed {
            emit(app, json!({ "kind": "presence" }));
        }
        return;
    }

    if topic != dm_topic(self_lower) {
        return;
    }
    let Ok(value) = serde_json::from_slice::<Value>(payload) else {
        return;
    };
    let from = value
        .get("from")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .trim()
        .to_string();
    if from.is_empty() || key_of(&from) == self_lower {
        return;
    }
    let key = key_of(&from);
    let entry = match value.get("type").and_then(Value::as_str) {
        Some("chat") => {
            let text = value
                .get("text")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string();
            json!({
                "type": "chat",
                "from": from,
                "text": text,
                "at": value.get("at").and_then(Value::as_u64).unwrap_or_else(now_secs),
            })
        }
        Some("sync-build") => json!({
            "type": "build-offer",
            "from": from,
            "manifest": value.get("manifest").cloned().unwrap_or(Value::Null),
        }),
        Some("sync-servers") => json!({
            "type": "servers-offer",
            "from": from,
            "servers": value.get("servers").cloned().unwrap_or(Value::Null),
        }),
        _ => return,
    };
    {
        let mut state = cloud().lock().unwrap();
        push_history(&mut state, &key, entry.clone());
    }
    emit(
        app,
        json!({ "kind": "dm", "friend": key, "message": entry }),
    );
}

async fn run_session<R: tauri::Runtime>(app: AppHandle<R>, nickname: String) -> anyhow::Result<()> {
    let self_lower = key_of(&nickname);
    let mut request = BROKER_URL.into_client_request()?;
    request
        .headers_mut()
        .insert(SEC_WEBSOCKET_PROTOCOL, HeaderValue::from_static("mqtt"));
    let (mut socket, _) = tokio::time::timeout(
        Duration::from_secs(12),
        async_tungstenite::tokio::connect_async(request),
    )
    .await
    .context("cloud broker connection timed out")??;

    let presence = presence_topic(&nickname);
    let inbox = dm_topic(&nickname);
    let started_at = now_secs();
    let client_id = format!(
        "kumo-{}-{}",
        self_lower,
        &Uuid::new_v4().simple().to_string()[..8]
    );
    let will = json!({
        "app": "kumo",
        "name": nickname,
        "online": false,
        "ts": now_secs(),
    });
    socket
        .send(Message::Binary(
            connect_packet(&client_id, &presence, will.to_string().as_bytes()).into(),
        ))
        .await?;
    socket
        .send(Message::Binary(
            subscribe_packet(1, &[format!("{TOPIC_ROOT}/presence/+"), inbox.clone()]).into(),
        ))
        .await?;

    let (tx, mut rx) = mpsc::unbounded_channel::<Vec<u8>>();
    {
        let mut state = cloud().lock().unwrap();
        state.outbound = Some(tx);
        state.nickname = Some(nickname.clone());
        state.connected = false;
    }

    let (mut write, mut read) = socket.split();
    let mut buffer: Vec<u8> = Vec::new();
    let mut heartbeat = tokio::time::interval(HEARTBEAT);
    let mut ping = tokio::time::interval(PING_EVERY);
    heartbeat.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    ping.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);

    loop {
        tokio::select! {
            _ = heartbeat.tick() => {
                let still_current = current_nickname()
                    .await
                    .is_some_and(|current| key_of(&current) == self_lower);
                if !still_current {
                    break;
                }
                let instance = latest_instance().await.map(|(_, name)| name).unwrap_or_default();
                let payload = json!({
                    "app": "kumo",
                    "name": nickname,
                    "instance": instance,
                    "startedAt": started_at,
                    "ts": now_secs(),
                    "online": true,
                });
                write
                    .send(Message::Binary(publish_value(&presence, &payload, true).into()))
                    .await?;
            }
            _ = ping.tick() => {
                write.send(Message::Binary(vec![0xC0, 0x00].into())).await?;
            }
            Some(bytes) = rx.recv() => {
                write.send(Message::Binary(bytes.into())).await?;
            }
            message = read.next() => {
                match message {
                    Some(Ok(Message::Binary(data))) => {
                        buffer.extend_from_slice(&data);
                        for packet in drain_packets(&mut buffer) {
                            let packet_type = packet[0] >> 4;
                            match packet_type {
                                2 => {
                                    let accepted = packet.get(3).copied().unwrap_or(1) == 0;
                                    if !accepted {
                                        return Err(anyhow!("cloud broker rejected the connection"));
                                    }
                                    let mut state = cloud().lock().unwrap();
                                    state.connected = true;
                                    drop(state);
                                    emit(&app, json!({
                                        "kind": "status",
                                        "connected": true,
                                        "nickname": nickname,
                                    }));
                                }
                                3 => handle_publish(&app, &self_lower, &packet),
                                _ => {}
                            }
                        }
                    }
                    Some(Ok(Message::Close(_))) | None => break,
                    Some(Err(error)) => return Err(error.into()),
                    _ => {}
                }
            }
        }
    }

    let _ = write
        .send(Message::Binary(publish_bytes(&presence, b"", true).into()))
        .await;
    let _ = write.send(Message::Close(None)).await;
    {
        let mut state = cloud().lock().unwrap();
        state.outbound = None;
        state.connected = false;
    }
    Ok(())
}

pub fn start<R: tauri::Runtime>(app: AppHandle<R>) {
    tauri::async_runtime::spawn(async move {
        loop {
            let Some(nickname) = current_nickname().await else {
                tokio::time::sleep(Duration::from_secs(10)).await;
                continue;
            };
            {
                let mut state = cloud().lock().unwrap();
                state.nickname = Some(nickname.clone());
                state.connected = false;
            }
            match run_session(app.clone(), nickname.clone()).await {
                Ok(()) => tracing::info!("friends cloud session closed"),
                Err(error) => tracing::warn!("friends cloud session error: {error}"),
            }
            {
                let mut state = cloud().lock().unwrap();
                state.connected = false;
                state.outbound = None;
            }
            emit(
                &app,
                json!({ "kind": "status", "connected": false, "nickname": nickname }),
            );
            tokio::time::sleep(Duration::from_secs(4)).await;
        }
    });
}

// --- Tauri commands ------------------------------------------------------

#[tauri::command]
pub async fn friends_cloud_status() -> Result<CloudStatus> {
    let state = cloud().lock().unwrap();
    Ok(CloudStatus {
        nickname: state.nickname.clone(),
        connected: state.connected,
    })
}

#[tauri::command]
pub async fn friends_cloud_history(friend: String) -> Result<Vec<Value>> {
    let key = key_of(&friend);
    let state = cloud().lock().unwrap();
    Ok(state
        .history
        .get(&key)
        .map(|queue| queue.iter().cloned().collect())
        .unwrap_or_default())
}

#[tauri::command]
pub async fn friends_cloud_send(friend: String, text: String) -> Result<()> {
    let friend = friend.trim().to_string();
    let text = text.trim().to_string();
    if friend.is_empty() || text.is_empty() {
        return Ok(());
    }
    let mut state = cloud().lock().unwrap();
    let Some(nickname) = state.nickname.clone() else {
        return Err(anyhow!("Увійдіть у Minecraft-акаунт, щоб писати друзям.").into());
    };
    let entry = json!({
        "type": "chat",
        "from": nickname,
        "text": text,
        "at": now_secs(),
    });
    let bytes = publish_value(&dm_topic(&friend), &entry, false);
    queue_outbound(&mut state, bytes)?;
    push_history(&mut state, &key_of(&friend), entry);
    Ok(())
}

#[tauri::command]
pub async fn friends_cloud_sync_build(
    friend: String,
    instance_id: Option<String>,
) -> Result<BuildManifest> {
    let instance_id = match instance_id {
        Some(id) if !id.is_empty() => id,
        _ => latest_instance()
            .await
            .map(|(id, _)| id)
            .context("У вас ще немає жодної збірки для синхронізації")?,
    };
    let manifest = friends_local::friends_build_manifest(instance_id).await?;
    send_offer(&friend, "sync-build", json!({ "manifest": manifest }))?;
    Ok(manifest)
}

#[tauri::command]
pub async fn friends_cloud_sync_servers(friend: String) -> Result<usize> {
    let servers = collect_servers().await;
    if servers.is_empty() {
        return Err(anyhow!("У вас ще немає збережених серверів").into());
    }
    let count = servers.len();
    send_offer(&friend, "sync-servers", json!({ "servers": servers }))?;
    Ok(count)
}

fn send_offer(friend: &str, kind: &str, extra: Value) -> Result<()> {
    let mut state = cloud().lock().unwrap();
    let Some(nickname) = state.nickname.clone() else {
        return Err(anyhow!("Увійдіть у Minecraft-акаунт, щоб ділитися з друзями.").into());
    };
    let mut payload = match extra {
        Value::Object(map) => map,
        _ => serde_json::Map::new(),
    };
    payload.insert("type".into(), Value::String(kind.to_string()));
    payload.insert("from".into(), Value::String(nickname));
    let bytes = publish_value(&dm_topic(friend), &Value::Object(payload), false);
    queue_outbound(&mut state, bytes)
}

async fn collect_servers() -> Vec<ServerSyncEntry> {
    let mut entries: Vec<ServerSyncEntry> = Vec::new();
    if let Ok(servers) = theseus::instance::list_synced_servers().await {
        for server in servers {
            entries.push(ServerSyncEntry {
                name: server.name,
                address: server.address,
                platform: "auto".to_string(),
            });
        }
    }
    if let Ok(file) = friends_local::load_file().await {
        for server in file.servers {
            if entries
                .iter()
                .any(|entry| entry.address.eq_ignore_ascii_case(&server.address))
            {
                continue;
            }
            entries.push(ServerSyncEntry {
                name: server.name,
                address: server.address,
                platform: server.platform,
            });
        }
    }
    entries
}
