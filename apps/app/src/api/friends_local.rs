//! Local friends and live server status scanning for each game profile.

use std::collections::{HashMap, HashSet};
use std::process::Stdio;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use anyhow::{Context, anyhow};
use base64::Engine;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::{AppHandle, Emitter};
use tauri_plugin_notification::NotificationExt;
use theseus::instance::QuickPlayType;
use theseus::prelude::{InstanceLink, ModLoader, State};
use theseus::server_address::ServerAddress;
use tokio::process::Command;
use tokio::task::JoinSet;
use tokio::time::sleep;
use uuid::Uuid;

use super::friends_cloud;
use crate::api::Result;

const DEFAULT_BEDROCK_PORT: u16 = 19132;
const SCAN_TIMEOUT: Duration = Duration::from_secs(3);
const NOTIFY_INTERVAL: Duration = Duration::from_secs(45);
const BORE_RELAY: &str = "bore.pub";
const BORE_LOCAL_PORT: u16 = 25565;

/// Tracks active bore.pub tunnels keyed by instance ID so they can be torn down
/// when the game stops or the user closes the world share.
static ACTIVE_TUNNELS: OnceLock<
    Mutex<HashMap<String, tokio::task::JoinHandle<()>>>,
> = OnceLock::new();

fn active_tunnels()
-> &'static Mutex<HashMap<String, tokio::task::JoinHandle<()>>> {
    ACTIVE_TUNNELS.get_or_init(|| Mutex::new(HashMap::new()))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalFriend {
    pub id: String,
    pub name: String,
    #[serde(default = "default_platform")]
    pub platform: String,
    #[serde(default)]
    pub note: String,
    #[serde(default)]
    pub pinned: bool,
    #[serde(default)]
    pub source: Option<String>,
    #[serde(default)]
    pub avatar_url: Option<String>,
    #[serde(default)]
    pub minecraft_name: Option<String>,
    #[serde(default)]
    pub kumo_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalServer {
    pub id: String,
    pub name: String,
    pub address: String,
    #[serde(default = "default_platform")]
    pub platform: String,
}

fn default_platform() -> String {
    "auto".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct FriendsSettings {
    pub notifications: bool,
    pub notifications_decided: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct FriendsFile {
    pub friends: Vec<LocalFriend>,
    pub servers: Vec<LocalServer>,
    pub settings: FriendsSettings,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RadarMatch {
    pub name: String,
    pub address: String,
    pub platform: String,
    pub players_online: Option<i64>,
    pub players_max: Option<i64>,
    pub version: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RadarFriend {
    pub id: String,
    pub name: String,
    pub note: String,
    pub pinned: bool,
    pub online: bool,
    /// `kumo` | `java` | `bedrock` | `unknown`
    pub client: String,
    pub kumo_instance: Option<String>,
    pub session_seconds: Option<u64>,
    pub servers: Vec<RadarMatch>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RadarResult {
    pub friends: Vec<RadarFriend>,
    pub server_count: usize,
    pub responded_count: usize,
    pub scanned_at: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct JoinResult {
    /// `java` | `bedrock`
    pub kind: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SkinData {
    pub data_url: String,
    pub slim: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BuildMod {
    pub version_id: String,
    pub project_id: String,
    #[serde(default)]
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BuildManifest {
    pub name: String,
    pub game_version: String,
    pub loader: String,
    #[serde(default)]
    pub loader_version: Option<String>,
    #[serde(default)]
    pub mods: Vec<BuildMod>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerSyncEntry {
    pub name: String,
    pub address: String,
    #[serde(default = "default_platform")]
    pub platform: String,
}

#[derive(Debug, Clone)]
struct Target {
    name: String,
    address: String,
    platform: String,
}

#[derive(Debug, Clone)]
struct ScanHit {
    target: Target,
    platform: &'static str,
    version: Option<String>,
    players_online: Option<i64>,
    players_max: Option<i64>,
    sample_names: Vec<String>,
}

static SESSIONS: OnceLock<Mutex<HashMap<String, Instant>>> = OnceLock::new();
static LAST_ONLINE: OnceLock<Mutex<Vec<String>>> = OnceLock::new();
static SKIN_CACHE: OnceLock<
    Mutex<HashMap<String, (Instant, Option<SkinData>)>>,
> = OnceLock::new();
static NOTIFICATIONS_CHANGED: tokio::sync::Notify = tokio::sync::Notify::const_new();

fn fail<T>(message: impl Into<String>) -> Result<T> {
    Err(anyhow!(message.into()).into())
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

async fn friends_file_path() -> Result<std::path::PathBuf> {
    let dir = settings_dir().await?;
    let profile = theseus::minecraft_auth::get_default_user().await?;
    Ok(dir.join(match profile {
        Some(id) => format!("kumo_friends_{id}.json"),
        None => "friends.json".to_string(),
    }))
}

async fn settings_dir() -> Result<std::path::PathBuf> {
    let state = State::get().await?;
    Ok(state.directories.settings_dir.clone())
}

pub(crate) async fn load_file() -> Result<FriendsFile> {
    let path = friends_file_path().await?;
    let bytes = match tokio::fs::read(&path).await {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Ok(FriendsFile::default());
        }
        Err(error) => return Err(error.into()),
    };

    Ok(serde_json::from_slice(&bytes).unwrap_or_default())
}

async fn save_file(file: &FriendsFile) -> Result<()> {
    let dir = settings_dir().await?;
    tokio::fs::create_dir_all(&dir).await?;
    let bytes = serde_json::to_vec_pretty(file)?;
    tokio::fs::write(friends_file_path().await?, bytes).await?;
    Ok(())
}

fn normalize_platform(value: &str) -> Result<String> {
    let platform = value.trim().to_ascii_lowercase();
    match platform.as_str() {
        "auto" | "java" | "bedrock" => Ok(platform),
        _ => fail(format!("unknown platform: {value}")),
    }
}

fn split_address(address: &str, default_port: u16) -> (String, u16) {
    let trimmed = address
        .trim()
        .trim_start_matches("minecraft://")
        .trim_end_matches('/');
    if let Some((host, port)) = trimmed.rsplit_once(':')
        && let Ok(port) = port.parse::<u16>()
        && !host.is_empty()
        && !host.contains(':')
    {
        return (host.to_string(), port);
    }
    (trimmed.to_string(), default_port)
}

fn base_version(name: &str) -> String {
    for token in name.split(|c: char| !(c.is_ascii_digit() || c == '.')) {
        if token.matches('.').count() >= 1
            && token.chars().any(|c| c.is_ascii_digit())
        {
            return token.trim_matches('.').to_string();
        }
    }
    name.trim().to_string()
}

async fn ping_java(address: &str) -> Option<ScanHit> {
    let status = tokio::time::timeout(
        SCAN_TIMEOUT,
        theseus::worlds::get_server_status(address, None),
    )
    .await
    .ok()?
    .ok()?;

    Some(ScanHit {
        target: Target {
            name: String::new(),
            address: address.to_string(),
            platform: "java".to_string(),
        },
        platform: "java",
        version: status.version.as_ref().map(|v| v.name.clone()),
        players_online: status.players.as_ref().map(|p| p.online as i64),
        players_max: status.players.as_ref().map(|p| p.max as i64),
        sample_names: status
            .players
            .as_ref()
            .map(|p| p.sample.iter().map(|s| s.name.clone()).collect())
            .unwrap_or_default(),
    })
}

async fn ping_bedrock(host: &str, port: u16) -> Option<ScanHit> {
    const MAGIC: [u8; 16] = [
        0x00, 0xff, 0xff, 0x00, 0xfe, 0xfe, 0xfe, 0xfe, 0xfd, 0xfd, 0xfd, 0xfd,
        0x12, 0x34, 0x56, 0x78,
    ];

    let socket = tokio::net::UdpSocket::bind("0.0.0.0:0").await.ok()?;
    socket.connect((host, port)).await.ok()?;

    let mut request = Vec::with_capacity(33);
    request.push(0x01);
    request.extend_from_slice(&(now_ms() as i64).to_be_bytes());
    request.extend_from_slice(&MAGIC);
    request.extend_from_slice(&0x1234_5678_9abc_def0i64.to_be_bytes());

    let mut response = [0u8; 2048];
    let received = {
        let _ = socket.send(&request).await;
        tokio::time::timeout(SCAN_TIMEOUT, socket.recv(&mut response))
            .await
            .ok()?
            .ok()?
    };
    if received < 35 || response[0] != 0x1c {
        return None;
    }

    let length = u16::from_be_bytes([response[33], response[34]]) as usize;
    let end = (35 + length).min(received);
    let payload = String::from_utf8_lossy(&response[35..end]);
    let parts: Vec<&str> = payload.split(';').collect();
    if parts.len() < 6 {
        return None;
    }

    Some(ScanHit {
        target: Target {
            name: String::new(),
            address: format!("{host}:{port}"),
            platform: "bedrock".to_string(),
        },
        platform: "bedrock",
        version: parts
            .get(3)
            .map(|v| v.to_string())
            .filter(|v| !v.is_empty()),
        players_online: parts.get(4).and_then(|v| v.parse().ok()),
        players_max: parts.get(5).and_then(|v| v.parse().ok()),
        sample_names: Vec::new(),
    })
}

async fn scan_target(target: Target) -> Option<ScanHit> {
    let mut hit = match target.platform.as_str() {
        "java" => ping_java(&target.address).await,
        "bedrock" => {
            let (host, port) =
                split_address(&target.address, DEFAULT_BEDROCK_PORT);
            ping_bedrock(&host, port).await
        }
        _ => {
            let java = ping_java(&target.address).await;
            if java.is_some() {
                java
            } else {
                let (host, port) =
                    split_address(&target.address, DEFAULT_BEDROCK_PORT);
                ping_bedrock(&host, port).await
            }
        }
    }?;
    hit.target = target;
    Some(hit)
}

async fn collect_targets(file: &FriendsFile) -> Vec<Target> {
    let mut targets = Vec::new();
    let mut seen = HashSet::new();
    let mut push = |name: String, address: String, platform: String| {
        let address = address.trim().to_string();
        if address.is_empty() {
            return;
        }
        let (host, port) = split_address(&address, 25565);
        let key = format!("{}:{port}", host.to_ascii_lowercase());
        if !seen.insert(key) {
            return;
        }
        let name = if name.trim().is_empty() {
            address.clone()
        } else {
            name
        };
        targets.push(Target {
            name,
            address,
            platform,
        });
    };

    match theseus::instance::list_instance_server_addresses().await {
        Ok(servers) => {
            for (name, address) in servers {
                push(name, address, "java".to_string());
            }
        }
        Err(error) => {
            tracing::warn!("Could not collect instance servers: {error}")
        }
    }

    for server in &file.servers {
        push(
            server.name.clone(),
            server.address.clone(),
            server.platform.clone(),
        );
    }

    targets
}

fn sessions() -> &'static Mutex<HashMap<String, Instant>> {
    SESSIONS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn last_online() -> &'static Mutex<Vec<String>> {
    LAST_ONLINE.get_or_init(|| Mutex::new(Vec::new()))
}

async fn radar_scan() -> RadarResult {
    let file = load_file().await.unwrap_or_default();
    let targets = collect_targets(&file).await;
    let target_count = targets.len();
    let friend_snapshot = file.friends;

    let mut set: JoinSet<Option<ScanHit>> = JoinSet::new();
    let mut targets = targets.into_iter();
    for target in targets.by_ref().take(32) {
        set.spawn(async move { scan_target(target).await });
    }

    let mut hits: Vec<ScanHit> = Vec::with_capacity(target_count);
    while let Some(result) = set.join_next().await {
        if let Ok(Some(hit)) = result {
            hits.push(hit);
        }
        if let Some(target) = targets.next() {
            set.spawn(async move { scan_target(target).await });
        }
    }

    let cloud = friends_cloud::presence_snapshot();
    let now = now_secs();
    let mut friends: Vec<RadarFriend> =
        Vec::with_capacity(friend_snapshot.len());
    let mut registry = sessions().lock().unwrap();

    for friend in friend_snapshot {
        let key = friend.name.to_lowercase();
        let minecraft_name =
            friend.minecraft_name.as_deref().unwrap_or(&friend.name);
        let presence = cloud.get(&key);

        let mut matches: Vec<RadarMatch> = Vec::new();
        for hit in &hits {
            let name_match = hit
                .sample_names
                .iter()
                .any(|name| name.eq_ignore_ascii_case(minecraft_name));
            if name_match {
                matches.push(RadarMatch {
                    name: hit.target.name.clone(),
                    address: hit.target.address.clone(),
                    platform: hit.platform.to_string(),
                    players_online: hit.players_online,
                    players_max: hit.players_max,
                    version: hit.version.clone(),
                });
            }
        }

        let online = presence.is_some() || !matches.is_empty();
        let session_seconds = if let Some(presence) = presence {
            Some(now.saturating_sub(presence.started_at))
        } else if online {
            let started =
                registry.entry(key.clone()).or_insert_with(Instant::now);
            Some(started.elapsed().as_secs())
        } else {
            registry.remove(&key);
            None
        };

        let client = if presence.is_some() {
            "kumo".to_string()
        } else if let Some(first) = matches.first() {
            first.platform.clone()
        } else {
            "unknown".to_string()
        };

        friends.push(RadarFriend {
            id: friend.id,
            name: friend.name,
            note: friend.note,
            pinned: friend.pinned,
            online,
            client,
            kumo_instance: presence
                .map(|presence| presence.instance.clone())
                .filter(|instance| !instance.is_empty()),
            session_seconds,
            servers: matches,
        });
    }

    friends.sort_by(|a, b| {
        b.pinned
            .cmp(&a.pinned)
            .then_with(|| b.online.cmp(&a.online))
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });

    RadarResult {
        friends,
        server_count: target_count,
        responded_count: hits.len(),
        scanned_at: now_ms(),
    }
}

fn send_notification<R: tauri::Runtime>(
    app: &AppHandle<R>,
    title: &str,
    body: &str,
) {
    let _ = app.notification().builder().title(title).body(body).show();
}

pub(super) async fn run_monitor<R: tauri::Runtime>(app: AppHandle<R>) {
    let mut primed = false;
    loop {
        let enabled = load_file()
            .await
            .map(|file| file.settings.notifications)
            .unwrap_or(false);
        if !enabled {
            primed = false;
            NOTIFICATIONS_CHANGED.notified().await;
            continue;
        }

        let result = radar_scan().await;
        let online_now: Vec<String> = result
            .friends
            .iter()
            .filter(|friend| friend.online)
            .map(|friend| friend.name.to_lowercase())
            .collect();

        {
            let mut previous = last_online().lock().unwrap();
            if !primed {
                *previous = online_now;
                primed = true;
            } else {
                for friend in &result.friends {
                    if !friend.online
                        || previous.iter().any(|name| {
                            name.eq_ignore_ascii_case(&friend.name)
                        })
                    {
                        continue;
                    }
                    let where_playing = friend
                        .servers
                        .first()
                        .map(|server| {
                            format!("{} на {}", friend.name, server.name)
                        })
                        .unwrap_or_else(|| {
                            format!("{} зараз у грі", friend.name)
                        });
                    send_notification(
                        &app,
                        "Друг у грі",
                        &format!(
                            "{where_playing} — приєднуйтесь з Kumo app!"
                        ),
                    );
                }
                *previous = online_now;
            }
        }

        tokio::select! {
            _ = sleep(NOTIFY_INTERVAL) => {}
            _ = NOTIFICATIONS_CHANGED.notified() => {}
        }
    }
}

fn model_from_str(value: &str) -> ModLoader {
    match value {
        "forge" => ModLoader::Forge,
        "fabric" => ModLoader::Fabric,
        "quilt" => ModLoader::Quilt,
        "neoforge" => ModLoader::NeoForge,
        _ => ModLoader::Vanilla,
    }
}

async fn resolve_game_version(server_version: Option<&str>) -> String {
    if let Ok(catalog) = theseus::metadata::get_minecraft_versions().await {
        if let Some(server_version) = server_version {
            let candidate = base_version(server_version);
            if catalog.versions.iter().any(|v| v.id.0 == candidate) {
                return candidate;
            }
        }
        return catalog.latest.release.0;
    }
    server_version
        .map(base_version)
        .unwrap_or_else(|| "1.21.4".to_string())
}

async fn wait_for_instance(job_id: String) -> Result<String> {
    let job_uuid: Uuid = job_id.parse().context("invalid install job id")?;
    let started = Instant::now();
    loop {
        if started.elapsed() > Duration::from_secs(30 * 60) {
            return fail("profile installation timed out");
        }
        sleep(Duration::from_millis(2000)).await;
        let job = theseus::install::get_job(job_uuid).await?;
        match job.status {
            theseus::install::InstallJobStatus::Succeeded => {
                return Ok(job
                    .instance_id
                    .context("install job finished without an instance")?);
            }
            theseus::install::InstallJobStatus::Failed
            | theseus::install::InstallJobStatus::Interrupted
            | theseus::install::InstallJobStatus::Canceled => {
                let message =
                    job.error.map(|error| error.message).unwrap_or_else(|| {
                        "profile installation failed".to_string()
                    });
                return fail(message);
            }
            _ => {}
        }
    }
}

async fn join_java(address: &str) -> Result<JoinResult> {
    let ping = ping_java(address).await;
    let game_version = resolve_game_version(
        ping.as_ref().and_then(|hit| hit.version.as_deref()),
    )
    .await;

    let instances = theseus::instance::list().await?;
    let matching = instances
        .iter()
        .filter(|meta| meta.applied_content_set.game_version == game_version)
        .max_by_key(|meta| meta.instance.last_played);

    let instance_id = if let Some(meta) = matching {
        meta.instance.id.clone()
    } else {
        let snapshot = theseus::install::create_instance(
            format!("Kumo Radar {game_version}"),
            game_version.clone(),
            ModLoader::Fabric,
            None,
            None,
            None,
            InstanceLink::Unmanaged,
            None,
        )
        .await?;
        wait_for_instance(snapshot.job_id).await?
    };

    theseus::worlds::add_server_to_instance(
        &instance_id,
        address.to_string(),
        address.to_string(),
        theseus::worlds::ServerPackStatus::Prompt,
        None,
        None,
    )
    .await?;

    theseus::instance::run(
        &instance_id,
        QuickPlayType::Server(ServerAddress::Unresolved(address.to_string())),
    )
    .await?;

    Ok(JoinResult {
        kind: "java".to_string(),
        message: format!(
            "Запускаємо Minecraft ({game_version}) і підключаємося до {address}…"
        ),
    })
}

#[cfg(windows)]
fn bedrock_installed() -> bool {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    std::process::Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            "if (Get-AppxPackage -Name Microsoft.MinecraftUWP -ErrorAction SilentlyContinue) { exit 0 } else { exit 1 }",
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .status()
        .map(|status| status.success())
        .unwrap_or(false)
}

#[cfg(not(windows))]
fn bedrock_installed() -> bool {
    false
}

#[cfg(windows)]
fn open_bedrock_server(name: &str, address: &str) -> Result<()> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    let (host, port) = split_address(address, DEFAULT_BEDROCK_PORT);
    let encoded_name = urlencoding::encode(name);
    let url =
        format!("minecraft://?addExternalServer={encoded_name}|{host}:{port}");

    std::process::Command::new("cmd.exe")
        .args(["/C", "start", "", &url])
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .context("failed to open Minecraft Bedrock")?;
    Ok(())
}

#[cfg(not(windows))]
fn open_bedrock_server(_name: &str, _address: &str) -> Result<()> {
    fail("Minecraft Bedrock is only supported on Windows")
}

async fn join_bedrock(name: &str, address: &str) -> Result<JoinResult> {
    if !bedrock_installed() {
        return fail(
            "Minecraft Bedrock не знайдено на цьому ПК. Встановіть його з Microsoft Store, щоб приєднуватися до Bedrock-серверів.",
        );
    }
    open_bedrock_server(name, address)?;
    Ok(JoinResult {
        kind: "bedrock".to_string(),
        message: "Відкриваємо Minecraft Bedrock і додаємо сервер у список…"
            .to_string(),
    })
}

#[tauri::command]
pub async fn local_friends_list() -> Result<FriendsFile> {
    Ok(load_file().await?)
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MinecraftPlayer {
    pub username: String,
    pub id: String,
    pub avatar_url: String,
}

#[derive(Deserialize)]
struct PlayerDbResponse {
    code: String,
    success: bool,
    data: Option<PlayerDbData>,
}

#[derive(Deserialize)]
struct PlayerDbData {
    player: Option<PlayerDbPlayer>,
}

#[derive(Deserialize)]
struct PlayerDbPlayer {
    username: String,
    id: String,
}

#[tauri::command]
pub async fn lookup_minecraft_player(
    nickname: String,
) -> Result<Option<MinecraftPlayer>> {
    let nickname = nickname.trim();
    if !(3..=16).contains(&nickname.len())
        || !nickname
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'_')
    {
        return Ok(None);
    }

    let client = reqwest::Client::builder()
        .user_agent("KumoApp/1.0")
        .timeout(Duration::from_secs(8))
        .build()
        .context("Could not create Minecraft profile client")?;
    let response = client
        .get(format!(
            "https://playerdb.co/api/player/minecraft/{nickname}"
        ))
        .send()
        .await
        .context("Could not reach Minecraft profile service")?;
    let status = response.status();
    let body: PlayerDbResponse = response
        .json()
        .await
        .context("Invalid Minecraft profile response")?;
    if !body.success && body.code == "minecraft.invalid_username" {
        return Ok(None);
    }
    if !status.is_success() || !body.success {
        return fail(format!(
            "Minecraft profile service returned {status} ({})",
            body.code
        ));
    }
    let player = body
        .data
        .and_then(|data| data.player)
        .context("Missing Minecraft profile")?;
    if !player.username.eq_ignore_ascii_case(nickname)
        || Uuid::parse_str(&player.id).is_err()
    {
        return fail("Invalid Minecraft profile");
    }
    let id = player.id;
    let avatar_url = format!("https://mc-heads.net/avatar/{id}/64");
    Ok(Some(MinecraftPlayer {
        username: player.username,
        id,
        avatar_url,
    }))
}

#[tauri::command]
pub async fn local_friend_add(nickname: String) -> Result<FriendsFile> {
    let nickname = nickname.trim().to_string();
    if nickname.chars().count() < 3 {
        return fail("nickname must be at least 3 characters");
    }
    let mut file = load_file().await?;
    if file
        .friends
        .iter()
        .any(|friend| friend.name.eq_ignore_ascii_case(&nickname))
    {
        return fail("friend already added");
    }
    let player = lookup_minecraft_player(nickname)
        .await?
        .context("Minecraft player not found")?;
    let nickname = player.username;
    let source = Some("java".to_string());
    let avatar_url = Some(player.avatar_url);
    file.friends.push(LocalFriend {
        id: Uuid::new_v4().to_string(),
        name: nickname,
        platform: "java".to_string(),
        note: String::new(),
        pinned: false,
        source,
        avatar_url,
        minecraft_name: None,
        kumo_id: None,
    });
    save_file(&file).await?;
    Ok(file)
}

#[tauri::command]
pub async fn local_friend_upsert_kumo(
    kumo_id: String,
    username: String,
    minecraft_username: Option<String>,
    avatar_url: Option<String>,
) -> Result<FriendsFile> {
    let mut file = load_file().await?;
    let existing = file.friends.iter_mut().find(|friend| {
        friend.kumo_id.as_deref() == Some(&kumo_id)
            || (friend.source.as_deref() != Some("java")
                && friend.name.eq_ignore_ascii_case(&username))
    });
    if let Some(friend) = existing {
        friend.name = username;
        friend.source = Some("kumo".to_string());
        friend.avatar_url = avatar_url;
        friend.minecraft_name =
            minecraft_username.filter(|name| !name.trim().is_empty());
        friend.kumo_id = Some(kumo_id);
    } else {
        file.friends.push(LocalFriend {
            id: Uuid::new_v4().to_string(),
            name: username,
            platform: "auto".to_string(),
            note: String::new(),
            pinned: false,
            source: Some("kumo".to_string()),
            avatar_url,
            minecraft_name: minecraft_username
                .filter(|name| !name.trim().is_empty()),
            kumo_id: Some(kumo_id),
        });
    }
    save_file(&file).await?;
    Ok(file)
}

#[tauri::command]
pub async fn local_friend_remove(friend_id: String) -> Result<FriendsFile> {
    let mut file = load_file().await?;
    file.friends.retain(|friend| friend.id != friend_id);
    save_file(&file).await?;
    Ok(file)
}

#[tauri::command]
pub async fn local_friend_update(
    friend_id: String,
    note: Option<String>,
    pinned: Option<bool>,
) -> Result<FriendsFile> {
    let mut file = load_file().await?;
    if let Some(friend) = file
        .friends
        .iter_mut()
        .find(|friend| friend.id == friend_id)
    {
        if let Some(note) = note {
            friend.note = note.trim().to_string();
        }
        if let Some(pinned) = pinned {
            friend.pinned = pinned;
        }
    }
    save_file(&file).await?;
    Ok(file)
}

#[tauri::command]
pub async fn local_server_add(
    name: String,
    address: String,
    platform: String,
) -> Result<FriendsFile> {
    let address = address.trim().to_string();
    if address.is_empty() {
        return fail("server address cannot be empty");
    }
    let platform = normalize_platform(&platform)?;
    let name = if name.trim().is_empty() {
        address.clone()
    } else {
        name.trim().to_string()
    };
    let mut file = load_file().await?;
    if file
        .servers
        .iter()
        .any(|server| server.address.eq_ignore_ascii_case(&address))
    {
        return fail("server already added");
    }
    file.servers.push(LocalServer {
        id: Uuid::new_v4().to_string(),
        name,
        address,
        platform,
    });
    save_file(&file).await?;
    Ok(file)
}

#[tauri::command]
pub async fn local_server_remove(server_id: String) -> Result<FriendsFile> {
    let mut file = load_file().await?;
    file.servers.retain(|server| server.id != server_id);
    save_file(&file).await?;
    Ok(file)
}

#[tauri::command]
pub async fn friends_radar_scan() -> Result<RadarResult> {
    let mut enabled = super::friends::module_subscribe();
    if !*enabled.borrow_and_update() {
        return Err(anyhow!("Friends module is disabled").into());
    }
    tokio::select! {
        result = radar_scan() => Ok(result),
        _ = enabled.changed() => Err(anyhow!("Friends module was disabled").into()),
    }
}

#[tauri::command]
pub async fn friends_join(
    address: String,
    platform: Option<String>,
) -> Result<JoinResult> {
    let address = address.trim().to_string();
    if address.is_empty() {
        return fail("server address cannot be empty");
    }
    let platform = match platform.as_deref() {
        Some(value) => normalize_platform(value)?,
        None => "auto".to_string(),
    };

    let resolved = match platform.as_str() {
        "java" => "java".to_string(),
        "bedrock" => "bedrock".to_string(),
        _ => {
            if ping_java(&address).await.is_some() {
                "java".to_string()
            } else {
                let (host, port) =
                    split_address(&address, DEFAULT_BEDROCK_PORT);
                if ping_bedrock(&host, port).await.is_some() {
                    "bedrock".to_string()
                } else {
                    "java".to_string()
                }
            }
        }
    };

    if resolved == "bedrock" {
        join_bedrock(&address, &address).await
    } else {
        join_java(&address).await
    }
}

#[tauri::command]
pub async fn friends_notifications_set(enabled: bool) -> Result<FriendsFile> {
    let mut file = load_file().await?;
    file.settings.notifications = enabled;
    file.settings.notifications_decided = true;
    save_file(&file).await?;
    last_online().lock().unwrap().clear();
    NOTIFICATIONS_CHANGED.notify_one();
    Ok(file)
}

#[tauri::command]
pub async fn friends_skin(name: String) -> Result<Option<SkinData>> {
    let key = name.trim().to_lowercase();
    if key.is_empty() {
        return Ok(None);
    }

    {
        let cache = SKIN_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
        let mut cache = cache.lock().unwrap();
        if let Some((stored, data)) = cache.get(&key)
            && stored.elapsed() < Duration::from_secs(3600)
        {
            return Ok(data.clone());
        }
        cache.remove(&key);
    }

    let data = fetch_skin(&name).await;

    let cache = SKIN_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    cache
        .lock()
        .unwrap()
        .insert(key, (Instant::now(), data.clone()));

    Ok(data)
}

async fn fetch_skin(name: &str) -> Option<SkinData> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .build()
        .ok()?;

    let profile: Value = client
        .get(format!(
            "https://api.mojang.com/users/profiles/minecraft/{name}"
        ))
        .send()
        .await
        .ok()?
        .json()
        .await
        .ok()?;
    let id = profile.get("id")?.as_str()?;

    let session: Value = client
        .get(format!(
            "https://sessionserver.mojang.com/session/minecraft/profile/{id}"
        ))
        .send()
        .await
        .ok()?
        .json()
        .await
        .ok()?;

    let value = session
        .get("properties")?
        .as_array()?
        .first()?
        .get("value")?
        .as_str()?;
    let decoded = base64::engine::general_purpose::STANDARD
        .decode(value)
        .ok()?;
    let textures: Value = serde_json::from_slice(&decoded).ok()?;
    let skin_url = textures
        .get("textures")?
        .get("SKIN")?
        .get("url")?
        .as_str()?
        .to_string();
    let slim = textures
        .get("textures")?
        .get("SKIN")?
        .get("metadata")
        .and_then(|metadata| metadata.get("model"))
        .and_then(|model| model.as_str())
        .map(|model| model == "slim")
        .unwrap_or(false);

    let bytes = client.get(skin_url).send().await.ok()?.bytes().await.ok()?;
    let encoded = base64::engine::general_purpose::STANDARD.encode(bytes);

    Some(SkinData {
        data_url: format!("data:image/png;base64,{encoded}"),
        slim,
    })
}

#[tauri::command]
pub async fn friends_build_manifest(
    instance_id: String,
) -> Result<BuildManifest> {
    let metadata = theseus::instance::get(&instance_id)
        .await?
        .context("unknown instance")?;
    let content = metadata.applied_content_set;

    let projects = theseus::instance::get_projects(&instance_id, None).await?;
    let mut mods: Vec<BuildMod> = Vec::with_capacity(projects.len());
    for entry in projects.iter() {
        let (project_path, file) = entry.pair();
        if let Some(metadata) = &file.metadata {
            mods.push(BuildMod {
                version_id: metadata.version_id.clone(),
                project_id: metadata.project_id.clone(),
                name: project_path.clone(),
            });
        }
    }

    let loader = content.loader.as_str().to_string();
    Ok(BuildManifest {
        name: metadata.instance.name,
        game_version: content.game_version,
        loader,
        loader_version: content.loader_version,
        mods,
    })
}

#[tauri::command]
pub async fn friends_apply_build<R: tauri::Runtime>(
    app: AppHandle<R>,
    manifest: BuildManifest,
) -> Result<String> {
    let loader = model_from_str(&manifest.loader);
    let snapshot = theseus::install::create_instance(
        format!("{} (друг)", manifest.name),
        manifest.game_version.clone(),
        loader,
        manifest.loader_version.clone(),
        None,
        None,
        InstanceLink::Unmanaged,
        None,
    )
    .await?;
    let job_id = snapshot.job_id;

    tauri::async_runtime::spawn(async move {
        let result = async {
            let instance_id = wait_for_instance(job_id).await?;
            for m in &manifest.mods {
                let _ = theseus::instance::add_project_from_version(
                    &instance_id,
                    &m.version_id,
                    theseus::DownloadReason::Modpack,
                    None,
                )
                .await;
            }
            Ok::<String, crate::api::CommandError>(instance_id)
        }
        .await;

        let payload = match result {
            Ok(instance_id) => serde_json::json!({
                "kind": "build-applied",
                "instanceId": instance_id,
            }),
            Err(error) => serde_json::json!({
                "kind": "build-failed",
                "message": format!("{error:?}"),
            }),
        };
        let _ = app.emit("friends://room-event", payload);
    });

    Ok("Створюємо копію збірки та завантажуємо моди…".to_string())
}

#[tauri::command]
pub async fn friends_apply_servers(
    servers: Vec<ServerSyncEntry>,
) -> Result<FriendsFile> {
    let mut file = load_file().await?;
    for server in servers {
        if server.address.trim().is_empty() {
            continue;
        }
        if file.servers.iter().any(|existing| {
            existing.address.eq_ignore_ascii_case(&server.address)
        }) {
            continue;
        }
        file.servers.push(LocalServer {
            id: Uuid::new_v4().to_string(),
            name: if server.name.trim().is_empty() {
                server.address.clone()
            } else {
                server.name
            },
            address: server.address,
            platform: normalize_platform(&server.platform)
                .unwrap_or_else(|_| "auto".to_string()),
        });
    }
    save_file(&file).await?;
    Ok(file)
}

/// Opens the selected instance's world to LAN via a bore.pub public TCP tunnel
/// and returns the public connection address. The friend will receive a chat
/// invitation with this address so they can join over the internet.
#[tauri::command]
pub async fn friends_open_world_to_lan<R: tauri::Runtime>(
    _app: AppHandle<R>,
    instance_id: String,
) -> Result<JoinResult> {
    if !*super::friends::module_subscribe().borrow() {
        return Err(anyhow::anyhow!("Friends module is disabled").into());
    }
    // Resolve the instance name for the invitation message
    let metadata = theseus::instance::get(&instance_id)
        .await?
        .ok_or_else(|| anyhow::anyhow!("unknown instance"))?;
    let instance_name = metadata.instance.name.clone();

    // Stop any existing tunnel for this instance first
    stop_tunnel_for_instance(&instance_id);

    // Launch the instance as a local LAN server on localhost:25565
    theseus::instance::run(
        &instance_id,
        QuickPlayType::Server(ServerAddress::Unresolved(format!(
            "localhost:{BORE_LOCAL_PORT}"
        ))),
    )
    .await?;

    // Start a bore.pub TCP tunnel to expose the local LAN port to the internet
    let public_addr = start_bore_tunnel(instance_id.clone()).await?;

    Ok(JoinResult {
        kind: "java".to_string(),
        message: format!(
            "Відкрито мій світ «{instance_name}» для гри по мережі (LAN). Підключайтеся до {public_addr}"
        ),
    })
}

/// Starts a bore.pub TCP tunnel exposing the local Minecraft LAN port.
/// Returns the public address (e.g. bore.pub:34812) assigned by the relay,
/// falling back to the local address when no tunnel can be established.
async fn start_bore_tunnel(instance_id: String) -> Result<String> {
    let (tx, rx) = tokio::sync::oneshot::channel::<String>();
    let local_port = BORE_LOCAL_PORT.to_string();

    let handle = tokio::spawn(async move {
        let spawned = Command::new("bore")
            .args(["local", local_port.as_str(), "--to", BORE_RELAY])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .spawn();

        let mut child = match spawned {
            Ok(child) => child,
            Err(e) => {
                tracing::warn!("Unable to start bore tunnel: {e}");
                return;
            }
        };

        if let Some(stdout) = child.stdout.take() {
            use tokio::io::AsyncBufReadExt;

            let mut lines = tokio::io::BufReader::new(stdout).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                if let Some(addr) = extract_bore_address(&line) {
                    let _ = tx.send(addr);
                    break;
                }
            }
        }

        let _ = child.wait().await;
    });

    {
        let mut tunnels = active_tunnels().lock().unwrap();
        if !*super::friends::module_subscribe().borrow() {
            handle.abort();
            return Err(anyhow::anyhow!("Friends module is disabled").into());
        }
        tunnels.insert(instance_id, handle);
    }

    let fallback = format!("localhost:{BORE_LOCAL_PORT}");
    Ok(
        match tokio::time::timeout(Duration::from_secs(10), rx).await {
            Ok(Ok(addr)) => addr,
            _ => fallback,
        },
    )
}

/// Extracts a bore.pub public address from a log line.
fn extract_bore_address(line: &str) -> Option<String> {
    let marker = "bore.pub:";
    let start = line.find(marker)? + marker.len();
    let digits: String = line[start..]
        .chars()
        .take_while(|c| c.is_ascii_digit())
        .collect();
    if digits.is_empty() {
        None
    } else {
        Some(format!("{marker}{digits}"))
    }
}

/// Stops the bore.pub tunnel for the given instance, if any.
pub fn stop_tunnel_for_instance(instance_id: &str) {
    if let Some(handle) = active_tunnels().lock().unwrap().remove(instance_id) {
        handle.abort();
    }
}

/// Stops all active bore.pub tunnels. Called on app shutdown.
pub fn stop_all_tunnels() {
    for (_, handle) in active_tunnels().lock().unwrap().drain() {
        handle.abort();
    }
}
