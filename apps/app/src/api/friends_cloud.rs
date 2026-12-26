//! Cloud presence and 1-click chat for Kumo app friends, backed by a free
//! public MQTT broker over WebSocket. No room codes, IP addresses or UPnP:
//! every running launcher publishes its online status under its Minecraft
//! nickname and exchanges DMs through the same broker.

use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use anyhow::{Context, anyhow};
use async_tungstenite::tungstenite::Message;
use async_tungstenite::tungstenite::client::IntoClientRequest;
use async_tungstenite::tungstenite::http::HeaderValue;
use async_tungstenite::tungstenite::http::header::SEC_WEBSOCKET_PROTOCOL;
use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tauri::{AppHandle, Emitter};
use theseus::prelude::State;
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
const HISTORY_LIMIT: usize = 400;

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CloudStatus {
    pub nickname: Option<String>,
    pub connected: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct ChatFile {
    friend: String,
    messages: Vec<Value>,
    unread: u32,
    peer_read_at: u64,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatSnapshot {
    pub messages: Vec<Value>,
    pub peer_read_at: u64,
    pub unread: u32,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Conversation {
    pub key: String,
    pub friend: String,
    pub last_text: String,
    pub last_at: u64,
    pub last_kind: String,
    pub unread: u32,
    pub streak: u32,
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
    peer_read: HashMap<String, u64>,
    /// Friend whose chat panel is open right now: their incoming messages
    /// must not raise the unread badge.
    active: Option<String>,
}

static CLOUD: OnceLock<Mutex<CloudState>> = OnceLock::new();
/// Serialises read-modify-write cycles on `chats/*.json` so an incoming
/// message and a mark-read cannot overwrite each other.
static CHAT_FS: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

fn cloud() -> &'static Mutex<CloudState> {
    CLOUD.get_or_init(|| {
        Mutex::new(CloudState {
            connected: false,
            nickname: None,
            outbound: None,
            presence: HashMap::with_capacity(16),
            history: HashMap::with_capacity(16),
            peer_read: HashMap::with_capacity(16),
            active: None,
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

// --- Chat history on disk (`%AppData%\KumoApp\chats`) --------------------

async fn chats_dir() -> Option<PathBuf> {
    let state = State::get().await.ok()?;
    let dir = state.directories.settings_dir.join("chats");
    let _ = tokio::fs::create_dir_all(&dir).await;
    Some(dir)
}

fn chat_file_name(key: &str) -> String {
    let safe: String = key
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
        .collect();
    format!("{safe}.json")
}

async fn load_chat_at(dir: &Path, key: &str) -> ChatFile {
    match tokio::fs::read(dir.join(chat_file_name(key))).await {
        Ok(bytes) => {
            serde_json::from_slice::<ChatFile>(&bytes).unwrap_or_default()
        }
        Err(_) => ChatFile::default(),
    }
}

async fn save_chat_at(dir: &Path, key: &str, file: &ChatFile) {
    if let Ok(bytes) = serde_json::to_vec(file) {
        let _ = tokio::fs::write(dir.join(chat_file_name(key)), bytes).await;
    }
}

async fn load_chat(key: &str) -> ChatFile {
    match chats_dir().await {
        Some(dir) => {
            let _guard = CHAT_FS.lock().await;
            load_chat_at(&dir, key).await
        }
        None => ChatFile::default(),
    }
}

fn message_key(entry: &Value) -> String {
    if let Some(id) = entry.get("id").and_then(Value::as_str) {
        if !id.is_empty() {
            return format!("id:{id}");
        }
    }
    format!(
        "{:?}|{}|{}|{}",
        entry.get("type"),
        entry
            .get("from")
            .and_then(Value::as_str)
            .unwrap_or_default(),
        entry.get("at").and_then(Value::as_u64).unwrap_or_default(),
        entry
            .get("text")
            .and_then(Value::as_str)
            .unwrap_or_default()
    )
}

fn merge_messages(
    mut stored: Vec<Value>,
    live: &VecDeque<Value>,
) -> Vec<Value> {
    stored.reserve(live.len());
    stored.extend(live.iter().cloned());
    let mut seen = std::collections::HashSet::with_capacity(stored.len());
    stored.retain(|entry| seen.insert(message_key(entry)));
    stored.sort_by_key(|entry| {
        entry.get("at").and_then(Value::as_u64).unwrap_or(0)
    });
    if stored.len() > HISTORY_LIMIT {
        stored.drain(..stored.len() - HISTORY_LIMIT);
    }
    stored
}

/// Consecutive days (ending today or yesterday) with at least one message.
/// Returns 0 if the last message is older than yesterday.
fn compute_streak(messages: &[Value]) -> u32 {
    if messages.is_empty() {
        return 0;
    }
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let day_secs: u64 = 86_400;
    let today = now / day_secs;
    let last_at = messages
        .last()
        .and_then(|m| m.get("at").and_then(Value::as_u64))
        .unwrap_or(0);
    let last_day = last_at / day_secs;
    if last_day < today - 1 {
        return 0;
    }
    let mut streak: u32 = 0;
    let mut day = last_day;
    loop {
        let day_start = day * day_secs;
        let day_end = day_start + day_secs;
        let has_message = messages.iter().any(|m| {
            let t = m.get("at").and_then(Value::as_u64).unwrap_or(0);
            t >= day_start && t < day_end
        });
        if !has_message {
            break;
        }
        streak += 1;
        if day == 0 {
            break;
        }
        day -= 1;
    }
    streak
}

async fn persist_message(
    key: &str,
    display_name: &str,
    entry: Value,
    bump_unread: bool,
) {
    let Some(dir) = chats_dir().await else {
        return;
    };
    let _guard = CHAT_FS.lock().await;
    let mut file = load_chat_at(&dir, key).await;
    if file.friend.is_empty() && !display_name.trim().is_empty() {
        file.friend = display_name.trim().to_string();
    }
    if bump_unread {
        file.unread = file.unread.saturating_add(1);
    }
    file.messages.push(entry);
    if file.messages.len() > HISTORY_LIMIT {
        file.messages.drain(..file.messages.len() - HISTORY_LIMIT);
    }
    save_chat_at(&dir, key, &file).await;
}

async fn update_chat(key: &str, update: impl FnOnce(&mut ChatFile)) {
    let Some(dir) = chats_dir().await else {
        return;
    };
    let _guard = CHAT_FS.lock().await;
    let mut file = load_chat_at(&dir, key).await;
    update(&mut file);
    save_chat_at(&dir, key, &file).await;
}

/// Live cloud presence of friends, dropping stale heartbeats.
pub fn presence_snapshot() -> HashMap<String, CloudPresence> {
    let mut state = cloud().lock().unwrap();
    let now = Instant::now();
    state.presence.retain(|_, presence| {
        now.duration_since(presence.seen_at) < PRESENCE_TTL
    });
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
        .map(|meta| (meta.instance.id, meta.instance.name))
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
    sender.send(bytes).map_err(|_| {
        anyhow!("Немає з'єднання з хмарою Kumo. Спробуйте ще раз.").into()
    })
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

fn connect_packet(
    client_id: &str,
    will_topic: &str,
    will_payload: &[u8],
) -> Vec<u8> {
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
    let mut packets = Vec::with_capacity(4);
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

fn handle_publish<R: tauri::Runtime>(
    app: &AppHandle<R>,
    self_lower: &str,
    data: &[u8],
) {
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
    let topic =
        String::from_utf8_lossy(&data[index..index + topic_len]).to_string();
    index += topic_len;
    if qos > 0 {
        index += 2;
    }
    if index > data.len() {
        return;
    }
    let payload = &data[index..];

    if let Some(suffix) = topic.strip_prefix(&format!("{TOPIC_ROOT}/presence/"))
    {
        if suffix.eq_ignore_ascii_case(self_lower) {
            return;
        }
        let key = key_of(suffix);
        if payload.is_empty() {
            let removed =
                cloud().lock().unwrap().presence.remove(&key).is_some();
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
        let online =
            value.get("online").and_then(Value::as_bool).unwrap_or(true);
        if !online {
            let removed =
                cloud().lock().unwrap().presence.remove(&key).is_some();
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
            Some(previous) => {
                previous.instance != instance || previous.name != name
            }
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
    match value.get("type").and_then(Value::as_str) {
        Some("read") => {
            let at = value
                .get("at")
                .and_then(Value::as_u64)
                .unwrap_or_else(now_secs);
            cloud().lock().unwrap().peer_read.insert(key.clone(), at);
            persist_peer_read(key.clone(), at);
            emit(app, json!({ "kind": "read", "friend": key, "at": at }));
            return;
        }
        Some("typing") => {
            emit(app, json!({ "kind": "typing", "friend": key }));
            return;
        }
        _ => {}
    }
    let at = value
        .get("at")
        .and_then(Value::as_u64)
        .unwrap_or_else(now_secs);
    let id = value
        .get("id")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    let id = if id.is_empty() {
        Uuid::new_v4().simple().to_string()
    } else {
        id
    };
    let entry = match value.get("type").and_then(Value::as_str) {
        Some("chat") => {
            let text = value
                .get("text")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string();
            json!({
                "type": "chat",
                "id": id,
                "from": from,
                "text": text,
                "at": at,
            })
        }
        Some("sync-build") => json!({
            "type": "build-offer",
            "id": id,
            "from": from,
            "at": at,
            "manifest": value.get("manifest").cloned().unwrap_or(Value::Null),
        }),
        Some("sync-servers") => json!({
            "type": "servers-offer",
            "id": id,
            "from": from,
            "at": at,
            "servers": value.get("servers").cloned().unwrap_or(Value::Null),
        }),
        _ => return,
    };
    let unread = {
        let mut state = cloud().lock().unwrap();
        push_history(&mut state, &key, entry.clone());
        state.active.as_deref() != Some(key.as_str())
    };
    let display = entry
        .get("from")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    let persist_key = key.clone();
    let stored = entry.clone();
    tauri::async_runtime::spawn(async move {
        persist_message(&persist_key, &display, stored, unread).await;
    });
    emit(
        app,
        json!({ "kind": "dm", "friend": key, "message": entry }),
    );
    emit(app, json!({ "kind": "chat-list" }));
}

fn persist_peer_read(key: String, at: u64) {
    tauri::async_runtime::spawn(async move {
        update_chat(&key, |file| file.peer_read_at = at).await;
    });
}

async fn run_session<R: tauri::Runtime>(
    app: AppHandle<R>,
    nickname: String,
) -> anyhow::Result<()> {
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
            connect_packet(&client_id, &presence, will.to_string().as_bytes())
                .into(),
        ))
        .await?;
    socket
        .send(Message::Binary(
            subscribe_packet(
                1,
                &[format!("{TOPIC_ROOT}/presence/+"), inbox.clone()],
            )
            .into(),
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

pub(super) async fn run<R: tauri::Runtime>(app: AppHandle<R>) {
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
                Err(error) => {
                    tracing::warn!("friends cloud session error: {error}")
                }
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
}

pub(super) fn reset<R: tauri::Runtime>(app: &AppHandle<R>) {
    let nickname = {
        let mut state = cloud().lock().unwrap();
        state.connected = false;
        state.outbound = None;
        state.active = None;
        state.presence.clear();
        state.nickname.take()
    };
    emit(app, json!({ "kind": "status", "connected": false, "nickname": nickname }));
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
pub async fn friends_cloud_chat(friend: String) -> Result<ChatSnapshot> {
    let key = key_of(&friend);
    let file = load_chat(&key).await;
    let stored_peer_read_at = file.peer_read_at;
    let unread = file.unread;
    let mut state = cloud().lock().unwrap();
    if !state.peer_read.contains_key(&key) && stored_peer_read_at > 0 {
        state.peer_read.insert(key.clone(), stored_peer_read_at);
    }
    let peer_read_at = state
        .peer_read
        .get(&key)
        .copied()
        .unwrap_or(stored_peer_read_at);
    let messages = match state.history.get(&key) {
        Some(live) => merge_messages(file.messages, live),
        None => merge_messages(file.messages, &VecDeque::new()),
    };
    Ok(ChatSnapshot {
        messages,
        peer_read_at,
        unread,
    })
}

/// One row per saved conversation, newest first. Powers the Messages list
/// with last-message preview and unread badges even after a relaunch.
#[tauri::command]
pub async fn friends_cloud_conversations() -> Result<Vec<Conversation>> {
    let Some(dir) = chats_dir().await else {
        return Ok(Vec::new());
    };
    let _guard = CHAT_FS.lock().await;
    let Ok(mut entries) = tokio::fs::read_dir(&dir).await else {
        return Ok(Vec::new());
    };
    let mut list: Vec<Conversation> = Vec::with_capacity(16);
    while let Some(entry) = entries.next_entry().await.ok().flatten() {
        let path = entry.path();
        if path.extension().and_then(|ext| ext.to_str()) != Some("json") {
            continue;
        }
        let Some(key) = path.file_stem().and_then(|stem| stem.to_str()) else {
            continue;
        };
        let Ok(bytes) = tokio::fs::read(&path).await else {
            continue;
        };
        let Ok(file) = serde_json::from_slice::<ChatFile>(&bytes) else {
            continue;
        };
        let Some(last) = file.messages.last() else {
            continue;
        };
        let kind = last
            .get("type")
            .and_then(Value::as_str)
            .unwrap_or("chat")
            .to_string();
        let text = last
            .get("text")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        let display = if file.friend.trim().is_empty() {
            last.get("from")
                .and_then(Value::as_str)
                .unwrap_or(key)
                .to_string()
        } else {
            file.friend
        };
        list.push(Conversation {
            key: key.to_string(),
            friend: display,
            last_text: text,
            last_at: last.get("at").and_then(Value::as_u64).unwrap_or(0),
            last_kind: kind,
            unread: file.unread,
            streak: compute_streak(&file.messages),
        });
    }
    list.sort_by(|a, b| b.last_at.cmp(&a.last_at));
    Ok(list)
}

#[tauri::command]
pub async fn friends_cloud_send(friend: String, text: String) -> Result<Value> {
    let friend = friend.trim().to_string();
    let text = text.trim().to_string();
    if friend.is_empty() || text.is_empty() {
        return Err(anyhow!("Порожнє повідомлення").into());
    }
    let (entry, key) = {
        let mut state = cloud().lock().unwrap();
        let Some(nickname) = state.nickname.clone() else {
            return Err(anyhow!(
                "Увійдіть у Minecraft-акаунт, щоб писати друзям."
            )
            .into());
        };
        let entry = json!({
            "type": "chat",
            "id": Uuid::new_v4().simple().to_string(),
            "from": nickname,
            "text": text,
            "at": now_secs(),
        });
        let bytes = publish_value(&dm_topic(&friend), &entry, false);
        queue_outbound(&mut state, bytes)?;
        let key = key_of(&friend);
        push_history(&mut state, &key, entry.clone());
        (entry, key)
    };
    persist_message(&key, &friend, entry.clone(), false).await;
    Ok(entry)
}

/// Clears the unread badge and tells the peer that their messages were read,
/// so their bubbles get the second check mark.
#[tauri::command]
pub async fn friends_cloud_mark_read(friend: String) -> Result<()> {
    let friend = friend.trim().to_string();
    if friend.is_empty() {
        return Ok(());
    }
    let key = key_of(&friend);
    update_chat(&key, |file| file.unread = 0).await;
    let mut state = cloud().lock().unwrap();
    let Some(nickname) = state.nickname.clone() else {
        return Ok(());
    };
    let entry = json!({
        "type": "read",
        "from": nickname,
        "at": now_secs(),
    });
    if let Ok(bytes) = serde_json::to_vec(&entry) {
        let _ = queue_outbound(
            &mut state,
            publish_bytes(&dm_topic(&friend), &bytes, false),
        );
    }
    Ok(())
}

/// Marks which chat is on screen (`None` when the panel closes), so incoming
/// messages to an open conversation do not raise the unread badge.
#[tauri::command]
pub async fn friends_cloud_set_active(friend: Option<String>) -> Result<()> {
    let active = friend
        .map(|name| key_of(&name))
        .filter(|name| !name.is_empty());
    cloud().lock().unwrap().active = active;
    Ok(())
}

/// Best-effort "is typing" ping; never fails the composer when offline.
#[tauri::command]
pub async fn friends_cloud_typing(friend: String) -> Result<()> {
    let friend = friend.trim().to_string();
    if friend.is_empty() {
        return Ok(());
    }
    let mut state = cloud().lock().unwrap();
    let Some(nickname) = state.nickname.clone() else {
        return Ok(());
    };
    let entry = json!({ "type": "typing", "from": nickname });
    if let Ok(bytes) = serde_json::to_vec(&entry) {
        let _ = queue_outbound(
            &mut state,
            publish_bytes(&dm_topic(&friend), &bytes, false),
        );
    }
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
    let id = Uuid::new_v4().simple().to_string();
    let at = now_secs();
    let mut payload = match extra {
        Value::Object(map) => map,
        _ => serde_json::Map::new(),
    };
    let manifest = payload.get("manifest").cloned().unwrap_or(Value::Null);
    let servers = payload.get("servers").cloned().unwrap_or(Value::Null);
    payload.insert("type".into(), Value::String(kind.to_string()));
    payload.insert("id".into(), Value::String(id.clone()));
    payload.insert("at".into(), json!(at));
    let mut state = cloud().lock().unwrap();
    let Some(nickname) = state.nickname.clone() else {
        return Err(anyhow!(
            "Увійдіть у Minecraft-акаунт, щоб ділитися з друзями."
        )
        .into());
    };
    payload.insert("from".into(), Value::String(nickname.clone()));
    let bytes =
        publish_value(&dm_topic(friend), &Value::Object(payload), false);
    queue_outbound(&mut state, bytes)?;
    let stored = if kind == "sync-build" {
        json!({
            "type": "build-offer",
            "id": id,
            "from": nickname,
            "at": at,
            "manifest": manifest,
        })
    } else {
        json!({
            "type": "servers-offer",
            "id": id,
            "from": nickname,
            "at": at,
            "servers": servers,
        })
    };
    let key = key_of(friend);
    push_history(&mut state, &key, stored.clone());
    drop(state);
    let display = friend.to_string();
    tauri::async_runtime::spawn(async move {
        persist_message(&key, &display, stored, false).await;
    });
    Ok(())
}

async fn collect_servers() -> Vec<ServerSyncEntry> {
    let mut entries: Vec<ServerSyncEntry> = Vec::with_capacity(16);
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
            if entries.iter().any(|entry| {
                entry.address.eq_ignore_ascii_case(&server.address)
            }) {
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
