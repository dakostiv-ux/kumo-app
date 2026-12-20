use crate::api::Result;
use serde::Serialize;
use std::collections::VecDeque;
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const RELEASES_API_URL: &str =
    "https://api.github.com/repos/horizon-rust/horizon/releases";
const RELEASES_PER_PAGE: usize = 100;
const RELEASES_MAX_PAGES: usize = 5;
const CLIENTS_DIR: &str = "clients";
const DOWNLOADS_DIR: &str = "downloads";
const HORIZON_CLIENT_DIR: &str = "horizon-client";
const HORIZON_RELEASES_CACHE_FILE: &str = "releases-cache.json";
const WINDOWS_X64_CLIENT_ASSET: &str = "horizon-windows-x64.zip";
const FALLBACK_HORIZON_MINECRAFT_VERSION: &str = "26.3";
const FALLBACK_HORIZON_MINECRAFT_VERSIONS: &[&str] =
    &["26.3"];
const RELEASES_MEMORY_TTL: Duration = Duration::from_secs(10 * 60);
const RELEASES_DISK_TTL_SECS: u64 = 6 * 60 * 60;
const HORIZON_RESEARCH_LOCK_URLS: &[&str] = &[
    "https://raw.githubusercontent.com/horizon-rust/horizon/main/research-lock.json",
    "https://raw.githubusercontent.com/horizon-rust/horizon/master/research-lock.json",
    "https://raw.githubusercontent.com/horizon-rust/horizon/refs/heads/main/research-lock.json",
    "https://raw.githubusercontent.com/horizon-rust/horizon/refs/heads/master/research-lock.json",
];
// Embedded fallback template (used only when no local/remote lock exists). It is patched for the selected
// Minecraft version using Mojang piston-meta manifest data before horizon-prepare is invoked.
const EMBEDDED_RESEARCH_LOCK_TEMPLATE: &str = r#"{
  "minecraft": {
    "version": "26.3",
    "id": "26.3",
    "manifest_sha1": "",
    "accepted_manifest_sha1": [],
    "client": {},
    "server": {},
    "downloads": {
      "client": {},
      "server": {}
    }
  }
}"#;
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x08000000;

#[derive(Clone, Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MinecraftRustAsset {
    pub name: String,
    pub url: String,
    pub size: u64,
}

#[derive(Clone, Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MinecraftRustRelease {
    pub tag: String,
    pub name: Option<String>,
    pub url: String,
    pub published_at: Option<String>,
    #[serde(default)]
    pub prerelease: bool,
    #[serde(default)]
    pub body: Option<String>,
    pub assets: Vec<MinecraftRustAsset>,
}

#[derive(Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct HorizonReleasesDiskCache {
    fetched_at: u64,
    releases: Vec<MinecraftRustRelease>,
}

struct HorizonReleasesMemoryCache {
    fetched_at: Instant,
    releases: Vec<MinecraftRustRelease>,
}

static HORIZON_RELEASES_MEMORY_CACHE: LazyLock<
    tokio::sync::Mutex<Option<HorizonReleasesMemoryCache>>,
> = LazyLock::new(|| tokio::sync::Mutex::new(None));
static HORIZON_RELEASES_FETCH_LOCK: LazyLock<tokio::sync::Mutex<()>> =
    LazyLock::new(|| tokio::sync::Mutex::new(()));

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MinecraftRustClient {
    pub version: String,
    pub path: PathBuf,
    pub executable: Option<PathBuf>,
}

pub fn init<R: tauri::Runtime>() -> tauri::plugin::TauriPlugin<R> {
    tauri::plugin::Builder::new("minecraft-rust")
        .invoke_handler(tauri::generate_handler![
            minecraft_rust_root_dir,
            minecraft_rust_get_releases,
            minecraft_rust_select_asset,
            minecraft_rust_download,
            minecraft_rust_list_clients,
            minecraft_rust_launch,
            minecraft_rust_prepare_instance,
            minecraft_rust_launch_instance,
            minecraft_rust_supported_versions,
        ])
        .build()
}

async fn root_dir() -> Result<PathBuf> {
    Ok(theseus::State::get()
        .await?
        .directories
        .config_dir
        .join("minecraft-rust"))
}

fn http_client() -> reqwest::Client {
    reqwest::Client::builder()
        .user_agent("Kumo app minecraft-rust")
        .connect_timeout(Duration::from_secs(15))
        .timeout(Duration::from_secs(60))
        .build()
        .unwrap_or_else(|_| reqwest::Client::new())
}

static HORIZON_CACHE_LOCK: tokio::sync::Mutex<()> =
    tokio::sync::Mutex::const_new(());

fn horizon_client_root(state: &theseus::State) -> PathBuf {
    state.directories.metadata_dir().join(HORIZON_CLIENT_DIR)
}

fn versioned_client_dir(state: &theseus::State, version: &str) -> PathBuf {
    horizon_client_root(state).join(version)
}

fn legacy_shared_client_dir(state: &theseus::State) -> PathBuf {
    horizon_client_root(state).join("client")
}

fn path_is_link(path: &Path) -> bool {
    std::fs::symlink_metadata(path)
        .map(|meta| meta.file_type().is_symlink())
        .unwrap_or(false)
}

fn path_present(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok()
}

fn link_points_to(link: &Path, target: &Path) -> bool {
    let (Ok(link), Ok(target)) =
        (std::fs::canonicalize(link), std::fs::canonicalize(target))
    else {
        return false;
    };
    link == target
}

fn executable_marker(client_dir: &Path) -> PathBuf {
    client_dir.join(".local").join(".client-executable")
}

fn cached_executable(client_dir: &Path) -> Option<PathBuf> {
    let marker = executable_marker(client_dir);
    let executable =
        PathBuf::from(std::fs::read_to_string(marker).ok()?.trim());
    (executable.is_file() && executable_matches_arch(&executable))
        .then_some(executable)
}

fn write_executable_marker(client_dir: &Path, executable: &Path) {
    let marker = executable_marker(client_dir);
    if let Some(parent) = marker.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(marker, format!("{}\n", executable.display()));
}

fn remove_path_for_junction(path: &Path) -> Result<()> {
    if !path_present(path) {
        return Ok(());
    }
    #[cfg(windows)]
    {
        // Remove read-only attributes on Windows if any file/dir has it.
        let _ = std::process::Command::new("attrib")
            .arg("-r")
            .arg(path.join("*"))
            .arg("/s")
            .arg("/d")
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status();
    }
    if let Err(err) = std::fs::remove_dir_all(path) {
        if path.exists() {
            return Err(err.into());
        }
    }
    Ok(())
}

async fn move_dir_contents(from: &Path, to: &Path) -> Result<()> {
    tokio::fs::create_dir_all(to).await?;
    let mut entries = tokio::fs::read_dir(from).await?;
    while let Some(entry) = entries.next_entry().await? {
        tokio::fs::rename(entry.path(), to.join(entry.file_name())).await?;
    }
    Ok(())
}

#[tauri::command]
pub async fn minecraft_rust_root_dir() -> Result<PathBuf> {
    root_dir().await
}

fn is_safe_version_component(version: &str) -> bool {
    !version.is_empty()
        && version != "."
        && version != ".."
        && version.len() <= 64
        && version
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
}

fn push_supported_version(versions: &mut Vec<String>, version: &str) {
    let version = version.trim();
    if is_safe_version_component(version)
        && !versions.iter().any(|known| known == version)
    {
        versions.push(version.to_string());
    }
}

fn collect_lock_versions(lock: &serde_json::Value, versions: &mut Vec<String>) {
    if let Some(version) = lock_string(lock, "/minecraft/version") {
        push_supported_version(versions, version);
    }
    for pointer in [
        "/minecraft/default_version",
        "/minecraft/current_version",
        "/minecraft/supported_versions",
        "/minecraft/versions",
        "/minecraft/supported",
        "/supported_minecraft_versions",
        "/supported_versions",
    ] {
        let Some(value) = lock.pointer(pointer) else {
            continue;
        };
        match value {
            serde_json::Value::String(version) => {
                push_supported_version(versions, version);
            }
            serde_json::Value::Array(items) => {
                for item in items {
                    if let Some(version) = item.as_str() {
                        push_supported_version(versions, version);
                    } else if let Some(version) = item
                        .get("version")
                        .or_else(|| item.get("id"))
                        .and_then(|value| value.as_str())
                    {
                        push_supported_version(versions, version);
                    }
                }
            }
            serde_json::Value::Object(map) => {
                for version in map.keys() {
                    push_supported_version(versions, version);
                }
            }
            _ => {}
        }
    }
}

fn read_lock_file(path: &Path) -> Option<serde_json::Value> {
    let text = std::fs::read_to_string(path).ok()?;
    serde_json::from_str(&text).ok()
}

fn lock_version(lock: &serde_json::Value) -> Option<String> {
    let version = lock_string(lock, "/minecraft/version")?.trim();
    is_safe_version_component(version).then(|| version.to_string())
}

fn lock_version_pin<'a>(
    lock: &'a serde_json::Value,
    version: &str,
) -> Option<&'a serde_json::Value> {
    let game = lock.get("minecraft")?;
    if game.get("version").and_then(|value| value.as_str()) == Some(version) {
        return Some(game);
    }
    for pointer in ["/minecraft/versions", "/minecraft/supported_versions"] {
        let Some(entries) = lock.pointer(pointer) else {
            continue;
        };
        match entries {
            serde_json::Value::Object(map) => {
                if let Some(entry) = map.get(version)
                    && entry.is_object()
                {
                    return Some(entry);
                }
            }
            serde_json::Value::Array(items) => {
                for item in items {
                    if item
                        .get("version")
                        .or_else(|| item.get("id"))
                        .and_then(|value| value.as_str())
                        == Some(version)
                    {
                        return Some(item);
                    }
                }
            }
            _ => {}
        }
    }
    None
}

fn skip_horizon_scan_dir(name: &str) -> bool {
    name.starts_with('.')
        || matches!(
            name,
            "crates"
                | "exporters"
                | "tools"
                | "mods"
                | "saves"
                | "screenshots"
                | "logs"
                | "crash-reports"
                | "LICENSES"
        )
}

fn unix_timestamp_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0)
}

fn parse_github_release(value: serde_json::Value) -> Option<MinecraftRustRelease> {
    let tag = value
        .get("tag_name")
        .and_then(|v| v.as_str())?
        .trim()
        .to_string();
    if tag.is_empty() {
        return None;
    }
    let assets = value
        .get("assets")
        .and_then(|v| v.as_array())
        .map(|assets| {
            assets
                .iter()
                .filter_map(|asset| {
                    Some(MinecraftRustAsset {
                        name: asset
                            .get("name")
                            .and_then(|v| v.as_str())?
                            .to_string(),
                        url: asset
                            .get("browser_download_url")
                            .and_then(|v| v.as_str())?
                            .to_string(),
                        size: asset
                            .get("size")
                            .and_then(|v| v.as_u64())
                            .unwrap_or(0),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    Some(MinecraftRustRelease {
        tag,
        name: value
            .get("name")
            .and_then(|v| v.as_str())
            .map(ToString::to_string),
        url: value
            .get("html_url")
            .and_then(|v| v.as_str())
            .unwrap_or_default()
            .to_string(),
        published_at: value
            .get("published_at")
            .and_then(|v| v.as_str())
            .map(ToString::to_string),
        prerelease: value
            .get("prerelease")
            .and_then(|v| v.as_bool())
            .unwrap_or(false),
        body: value
            .get("body")
            .and_then(|v| v.as_str())
            .map(ToString::to_string),
        assets,
    })
}

async fn fetch_remote_horizon_releases() -> Result<Vec<MinecraftRustRelease>> {
    let client = http_client();
    let mut releases = Vec::new();
    for page in 1..=RELEASES_MAX_PAGES {
        let url = format!(
            "{RELEASES_API_URL}?per_page={RELEASES_PER_PAGE}&page={page}"
        );
        let response = client
            .get(&url)
            .header("Accept", "application/vnd.github+json")
            .send()
            .await?;
        if !response.status().is_success() {
            return Err(anyhow::anyhow!(
                "failed to fetch Minecraft Rust releases: {}",
                response.status()
            )
            .into());
        }
        let values: Vec<serde_json::Value> = response.json().await?;
        let count = values.len();
        releases.extend(values.into_iter().filter_map(parse_github_release));
        if count < RELEASES_PER_PAGE {
            break;
        }
    }
    if releases.is_empty() {
        return Err(anyhow::anyhow!(
            "no Minecraft Rust releases returned by GitHub"
        )
        .into());
    }
    Ok(releases)
}

async fn releases_cache_path() -> Option<PathBuf> {
    root_dir()
        .await
        .ok()
        .map(|root| root.join(HORIZON_RELEASES_CACHE_FILE))
}

fn read_releases_disk_cache(path: &Path) -> Option<HorizonReleasesDiskCache> {
    let text = std::fs::read_to_string(path).ok()?;
    serde_json::from_str(&text).ok()
}

async fn write_releases_disk_cache(
    path: &Path,
    releases: &[MinecraftRustRelease],
) {
    if let Some(parent) = path.parent() {
        let _ = tokio::fs::create_dir_all(parent).await;
    }
    let cache = HorizonReleasesDiskCache {
        fetched_at: unix_timestamp_secs(),
        releases: releases.to_vec(),
    };
    if let Ok(bytes) = serde_json::to_vec(&cache) {
        let _ = tokio::fs::write(path, bytes).await;
    }
}

async fn cached_releases_from_memory() -> Option<Vec<MinecraftRustRelease>> {
    let guard = HORIZON_RELEASES_MEMORY_CACHE.lock().await;
    guard
        .as_ref()
        .filter(|cache| cache.fetched_at.elapsed() < RELEASES_MEMORY_TTL)
        .map(|cache| cache.releases.clone())
}

async fn store_releases_in_memory(releases: &[MinecraftRustRelease]) {
    let mut guard = HORIZON_RELEASES_MEMORY_CACHE.lock().await;
    *guard = Some(HorizonReleasesMemoryCache {
        fetched_at: Instant::now(),
        releases: releases.to_vec(),
    });
}

async fn fetch_horizon_releases() -> Result<Vec<MinecraftRustRelease>> {
    if let Some(releases) = cached_releases_from_memory().await {
        return Ok(releases);
    }

    let _fetch_guard = HORIZON_RELEASES_FETCH_LOCK.lock().await;
    if let Some(releases) = cached_releases_from_memory().await {
        return Ok(releases);
    }

    let cache_path = releases_cache_path().await;
    let disk_cache = cache_path.as_deref().and_then(read_releases_disk_cache);
    if let Some(cache) = &disk_cache {
        let fresh = !cache.releases.is_empty()
            && unix_timestamp_secs().saturating_sub(cache.fetched_at)
                <= RELEASES_DISK_TTL_SECS;
        if fresh {
            store_releases_in_memory(&cache.releases).await;
            return Ok(cache.releases.clone());
        }
    }

    match fetch_remote_horizon_releases().await {
        Ok(releases) => {
            if let Some(path) = cache_path.as_deref() {
                write_releases_disk_cache(path, &releases).await;
            }
            store_releases_in_memory(&releases).await;
            Ok(releases)
        }
        Err(error) => {
            if let Some(cache) =
                disk_cache.filter(|cache| !cache.releases.is_empty())
            {
                store_releases_in_memory(&cache.releases).await;
                return Ok(cache.releases);
            }
            Err(error)
        }
    }
}

fn is_plausible_minecraft_version(version: &str) -> bool {
    if !is_safe_version_component(version) {
        return false;
    }
    let parts = version.split('.').collect::<Vec<_>>();
    if parts.len() < 2 || parts.len() > 4 {
        return false;
    }
    if !parts.iter().all(|part| {
        !part.is_empty() && part.chars().all(|c| c.is_ascii_digit())
    }) {
        return false;
    }
    let Ok(first) = parts[0].parse::<u32>() else {
        return false;
    };
    let Ok(second) = parts[1].parse::<u32>() else {
        return false;
    };
    match first {
        1 => (8..=99).contains(&second),
        20..=40 => second < 100,
        _ => false,
    }
}

fn plausible_version_tokens(text: &str) -> Vec<(usize, usize, String)> {
    let bytes = text.as_bytes();
    let mut tokens = Vec::new();
    let mut index = 0usize;
    while index < bytes.len() {
        let starts_token = bytes[index].is_ascii_digit()
            && (index == 0
                || (!bytes[index - 1].is_ascii_digit()
                    && bytes[index - 1] != b'.'));
        if !starts_token {
            index += 1;
            continue;
        }
        let start = index;
        let mut end = index;
        while end < bytes.len()
            && (bytes[end].is_ascii_digit() || bytes[end] == b'.')
        {
            end += 1;
        }
        let mut token = &text[start..end];
        while token.ends_with('.') {
            token = &token[..token.len() - 1];
        }
        let token_end = start + token.len();
        let followed_by_identifier = token_end < bytes.len()
            && (bytes[token_end].is_ascii_alphanumeric()
                || matches!(bytes[token_end], b'_' | b'-'));
        if !followed_by_identifier && is_plausible_minecraft_version(token) {
            tokens.push((start, token_end, token.to_string()));
        }
        index = end.max(index + 1);
    }
    tokens
}

fn tail_chars(text: &str, max_chars: usize) -> &str {
    let mut count = 0usize;
    for (index, _) in text.char_indices().rev() {
        count += 1;
        if count >= max_chars {
            return &text[index..];
        }
    }
    text
}

fn prefix_mentions_minecraft_version(prefix: &str) -> bool {
    let prefix = tail_chars(prefix, 200).to_ascii_lowercase();
    let words = prefix
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>();
    let mut index = words.len();
    while index > 0 {
        let word = words[index - 1];
        let filler = matches!(
            word,
            "v"
                | "version"
                | "java"
                | "edition"
                | "minecraft"
                | "the"
                | "of"
                | "for"
                | "on"
                | "in"
                | "to"
                | "a"
                | "an"
                | "is"
                | "supports"
                | "support"
                | "supported"
                | "targets"
                | "target"
                | "targeting"
                | "requires"
                | "require"
                | "required"
                | "using"
                | "with"
                | "copy"
                | "reimplementation"
                | "rewrite"
        );
        if !filler {
            break;
        }
        if matches!(
            word,
            "minecraft"
                | "java"
                | "supports"
                | "support"
                | "supported"
                | "targets"
                | "target"
                | "targeting"
                | "requires"
                | "require"
                | "required"
        ) {
            return true;
        }
        index -= 1;
    }
    false
}

fn extract_identifier_minecraft_versions(text: &str) -> Vec<String> {
    plausible_version_tokens(text)
        .into_iter()
        .map(|(_, _, version)| version)
        .collect()
}

fn extract_text_minecraft_versions(text: &str) -> Vec<String> {
    plausible_version_tokens(text)
        .into_iter()
        .filter(|(start, _, _)| {
            prefix_mentions_minecraft_version(&text[..*start])
        })
        .map(|(_, _, version)| version)
        .collect()
}

fn release_minecraft_versions(
    release: &MinecraftRustRelease,
) -> Vec<String> {
    let mut versions = Vec::new();
    let mut push_versions = |items: Vec<String>| {
        for version in items {
            push_supported_version(&mut versions, &version);
        }
    };
    push_versions(extract_identifier_minecraft_versions(&release.tag));
    if let Some(name) = &release.name {
        push_versions(extract_identifier_minecraft_versions(name));
    }
    if let Some(body) = &release.body {
        push_versions(extract_text_minecraft_versions(body));
    }
    for asset in &release.assets {
        push_versions(extract_identifier_minecraft_versions(&asset.name));
    }
    versions
}

fn asset_is_windows_x64_client(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    if !name.starts_with("horizon")
        || name.contains("launcher")
        || name.contains("server")
    {
        return false;
    }
    let windows = name.contains("windows")
        || name.contains("win64")
        || name.contains("win-")
        || name.contains("win_");
    let x64 = name.contains("x64")
        || name.contains("x86_64")
        || name.contains("amd64")
        || name.contains("win64");
    windows
        && x64
        && !name.contains("arm64")
        && !name.contains("aarch64")
}

fn windows_x64_asset_rank(name: &str) -> i32 {
    let name = name.to_ascii_lowercase();
    let mut score = 0;
    if name == WINDOWS_X64_CLIENT_ASSET {
        score += 100;
    }
    if name.ends_with(".zip") {
        score += 20;
    } else if name.ends_with(".exe") {
        score += 5;
    }
    if name.contains("client") {
        score += 2;
    }
    score
}

fn release_has_windows_x64_client(release: &MinecraftRustRelease) -> bool {
    release
        .assets
        .iter()
        .any(|asset| asset_is_windows_x64_client(&asset.name))
}

fn release_client_asset(
    release: &MinecraftRustRelease,
) -> Option<&MinecraftRustAsset> {
    let windows_asset = release
        .assets
        .iter()
        .filter(|asset| asset_is_windows_x64_client(&asset.name))
        .max_by_key(|asset| windows_x64_asset_rank(&asset.name));
    if windows_asset.is_some() || cfg!(windows) {
        return windows_asset;
    }
    release
        .assets
        .iter()
        .filter(|asset| asset_score(&asset.name) > 0)
        .max_by_key(|asset| asset_score(&asset.name))
}

fn ordered_releases_for_version<'a>(
    releases: &'a [MinecraftRustRelease],
    version: &str,
) -> Vec<&'a MinecraftRustRelease> {
    let mut exact = Vec::new();
    let mut remaining = Vec::new();
    for release in releases {
        if !release_has_windows_x64_client(release) {
            continue;
        }
        if release_minecraft_versions(release)
            .iter()
            .any(|known| known == version)
        {
            exact.push(release);
        } else {
            remaining.push(release);
        }
    }
    exact.extend(remaining);
    exact
}

fn compare_versions(a: &str, b: &str) -> std::cmp::Ordering {
    let parts = |version: &str| {
        version
            .split('.')
            .map(|part| part.parse::<u64>().unwrap_or(0))
            .collect::<Vec<_>>()
    };
    parts(a).cmp(&parts(b)).then_with(|| a.cmp(b))
}

fn supported_versions_for_releases(
    releases: &[MinecraftRustRelease],
) -> Vec<String> {
    let mut versions = Vec::new();
    for version in FALLBACK_HORIZON_MINECRAFT_VERSIONS {
        push_supported_version(&mut versions, version);
    }
    for release in releases {
        if !release_has_windows_x64_client(release) {
            continue;
        }
        for version in release_minecraft_versions(release) {
            push_supported_version(&mut versions, &version);
        }
    }
    versions.sort_by(|a, b| compare_versions(b, a));
    versions
}

fn resolve_instance_version(
    metadata: &theseus::data::InstanceMetadata,
) -> String {
    let selected = metadata.applied_content_set.game_version.trim();
    if is_safe_version_component(selected) {
        selected.to_string()
    } else {
        FALLBACK_HORIZON_MINECRAFT_VERSION.to_string()
    }
}

#[tauri::command]
pub async fn minecraft_rust_supported_versions() -> Result<Vec<String>> {
    let releases = fetch_horizon_releases().await.unwrap_or_default();
    Ok(supported_versions_for_releases(&releases))
}

#[tauri::command]
pub async fn minecraft_rust_get_releases() -> Result<Vec<MinecraftRustRelease>>
{
    fetch_horizon_releases().await
}

fn platform_keywords() -> &'static [&'static str] {
    if cfg!(target_os = "windows") {
        &["windows", "win32", "win64", "win", ".exe"]
    } else if cfg!(target_os = "macos") {
        &[
            "macos",
            "mac",
            "apple",
            "darwin",
            "aarch64",
            "universal",
            ".dmg",
            ".app",
        ]
    } else {
        &["linux", "gnu", "appimage", "x86_64"]
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum DetectedArch {
    X64,
    Arm64,
    Arm,
    X86,
}

fn detect_arch(name: &str) -> Option<DetectedArch> {
    let name = name.to_lowercase();
    if name.contains("x86_64")
        || name.contains("amd64")
        || name.contains("x64")
        || name.contains("win64")
    {
        return Some(DetectedArch::X64);
    }
    if name.contains("aarch64") || name.contains("arm64") {
        return Some(DetectedArch::Arm64);
    }
    if name.contains("armv7")
        || name.contains("armv6")
        || name.contains("arm-")
        || name.contains("arm_")
        || name.contains("armel")
        || name.contains("armhf")
    {
        return Some(DetectedArch::Arm);
    }
    if name.contains("x86")
        || name.contains("i686")
        || name.contains("i586")
        || name.contains("win32")
    {
        return Some(DetectedArch::X86);
    }
    None
}

fn current_arch() -> Option<DetectedArch> {
    match std::env::consts::ARCH {
        "x86_64" => Some(DetectedArch::X64),
        "aarch64" => Some(DetectedArch::Arm64),
        "arm" => Some(DetectedArch::Arm),
        "x86" => Some(DetectedArch::X86),
        _ => None,
    }
}

fn arch_matches(name: &str) -> bool {
    let Some(detected) = detect_arch(name) else {
        return true;
    };
    let Some(current) = current_arch() else {
        return true;
    };
    detected == current
}

fn os_matches(name: &str) -> bool {
    platform_keywords()
        .iter()
        .any(|keyword| name.contains(keyword))
}

fn asset_score(name: &str) -> i32 {
    let name = name.to_lowercase();
    if !name.starts_with("horizon")
        || !os_matches(&name)
        || !arch_matches(&name)
    {
        return 0;
    }

    let mut score = platform_keywords()
        .iter()
        .filter(|keyword| name.contains(**keyword))
        .count() as i32;
    if detect_arch(&name).is_some() {
        score += 2;
    }
    if name.contains("launcher") {
        score -= 5;
    }
    score
}

#[tauri::command]
pub fn minecraft_rust_select_asset(
    assets: Vec<MinecraftRustAsset>,
) -> Option<String> {
    assets
        .iter()
        .max_by_key(|asset| asset_score(&asset.name))
        .filter(|asset| asset_score(&asset.name) > 0)
        .map(|asset| asset.name.clone())
}

#[tauri::command]
pub async fn minecraft_rust_download(
    tag: String,
    asset_name: String,
    asset_url: String,
) -> Result<PathBuf> {
    let root = root_dir().await?;
    let download_dir = root.join(DOWNLOADS_DIR).join(&tag);
    tokio::fs::create_dir_all(&download_dir).await?;
    let destination = download_dir.join(&asset_name);

    let response = http_client().get(&asset_url).send().await?;
    if !response.status().is_success() {
        return Err(anyhow::anyhow!(
            "failed to download Minecraft Rust client: {}",
            response.status()
        )
        .into());
    }

    let bytes = response.bytes().await?;
    tokio::fs::write(&destination, &bytes).await?;
    Ok(destination)
}

#[cfg(windows)]
fn pe_machine_type(path: &Path) -> Option<u16> {
    use std::io::{Read, Seek, SeekFrom};

    let mut file = std::fs::File::open(path).ok()?;
    let mut dos_header = [0u8; 64];
    file.read_exact(&mut dos_header).ok()?;
    if &dos_header[0..2] != b"MZ" {
        return None;
    }

    let pe_offset =
        u32::from_le_bytes(dos_header[0x3c..0x40].try_into().ok()?) as u64;
    file.seek(SeekFrom::Start(pe_offset)).ok()?;
    let mut signature = [0u8; 4];
    file.read_exact(&mut signature).ok()?;
    if &signature != b"PE\0\0" {
        return None;
    }

    let mut machine = [0u8; 2];
    file.read_exact(&mut machine).ok()?;
    Some(u16::from_le_bytes(machine))
}

#[cfg(windows)]
fn expected_pe_machine() -> Option<u16> {
    match std::env::consts::ARCH {
        "x86_64" => Some(0x8664),
        "aarch64" => Some(0xAA64),
        "x86" => Some(0x14C),
        "arm" => Some(0x1C0),
        _ => None,
    }
}

fn executable_matches_arch(path: &Path) -> bool {
    #[cfg(windows)]
    {
        let Some(expected) = expected_pe_machine() else {
            return true;
        };
        pe_machine_type(path) == Some(expected)
    }
    #[cfg(not(windows))]
    {
        let _ = path;
        true
    }
}

fn executable_verifies_windows_x64(path: &Path) -> bool {
    #[cfg(windows)]
    {
        pe_machine_type(path) == Some(0x8664)
    }
    #[cfg(not(windows))]
    {
        let _ = path;
        true
    }
}

fn find_executable(dir: &Path) -> Option<PathBuf> {
    find_executable_recursive(dir)
}

#[tauri::command]
pub async fn minecraft_rust_list_clients() -> Result<Vec<MinecraftRustClient>> {
    let root = root_dir().await?;
    let clients_dir = root.join(CLIENTS_DIR);
    let mut clients = Vec::new();
    let Ok(entries) = tokio::fs::read_dir(&clients_dir).await else {
        return Ok(clients);
    };
    let mut entries = entries;
    while let Some(entry) = entries.next_entry().await? {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let version = entry.file_name().to_string_lossy().to_string();
        let executable = find_executable(&path);
        clients.push(MinecraftRustClient {
            version,
            path,
            executable,
        });
    }
    clients.sort_by(|a, b| b.version.cmp(&a.version));
    Ok(clients)
}

#[tauri::command]
pub async fn minecraft_rust_launch(
    client_path: PathBuf,
    profile_dir: Option<PathBuf>,
) -> Result<u32> {
    let executable = find_executable(&client_path).ok_or_else(|| {
        anyhow::anyhow!(
            "no Minecraft Rust executable found in {}",
            client_path.display()
        )
    })?;

    let mut command = std::process::Command::new(&executable);
    command
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    if let Some(profile_dir) = profile_dir {
        command.current_dir(&profile_dir);
        command.arg(&profile_dir);
    }

    let child = command.spawn()?;
    Ok(child.id())
}

async fn instance_context(
    instance_id: &str,
) -> Result<(theseus::data::InstanceMetadata, PathBuf)> {
    let state = theseus::State::get().await?;
    let metadata = theseus::instance::get(instance_id)
        .await?
        .ok_or_else(|| anyhow::anyhow!("unknown instance {instance_id}"))?;
    let instance_dir = state
        .directories
        .instances_dir()
        .join(&metadata.instance.path);
    Ok((metadata, instance_dir))
}

fn find_executable_recursive(dir: &Path) -> Option<PathBuf> {
    let mut executables = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(current) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&current) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                let skip = path
                    .file_name()
                    .and_then(|name| name.to_str())
                    .is_some_and(skip_horizon_scan_dir);
                if !skip {
                    stack.push(path);
                }
            } else if path.is_file() {
                let is_exe = path.file_name().is_some_and(|name| {
                    let name = name.to_string_lossy().to_lowercase();
                    name.starts_with("horizon")
                        || name.starts_with("minecraft-rust")
                        || (cfg!(windows) && name.ends_with(".exe"))
                });
                if is_exe && executable_matches_arch(&path) {
                    executables.push(path);
                }
            }
        }
    }
    executables.sort_by_key(|path| {
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        if name == "minecraft-rust.exe"
            || name == "minecraft-rust"
            || name == "horizon-client.exe"
            || name == "horizon-client"
            || name == "horizon.exe"
            || name == "horizon"
        {
            0
        } else if name.contains("minecraft-rust") {
            1
        } else if name.contains("horizon-client") || name.contains("client") {
            2
        } else if name.contains("horizon")
            && !(name.contains("ctl")
                || name.contains("prepare")
                || name.contains("server"))
        {
            3
        } else {
            4
        }
    });
    executables.into_iter().next()
}

async fn download_client_release(
    client_dir: &Path,
    version: &str,
) -> Result<Option<PathBuf>> {
    let releases = fetch_horizon_releases().await?;
    let candidates = ordered_releases_for_version(&releases, version);
    for release in candidates {
        let Some(asset) = release_client_asset(release) else {
            continue;
        };
        let Ok(response) = http_client().get(&asset.url).send().await else {
            continue;
        };
        if !response.status().is_success() {
            continue;
        }
        let Ok(bytes) = response.bytes().await else {
            continue;
        };
        let archive_path = client_dir.join(&asset.name);
        let _ = tokio::fs::create_dir_all(client_dir).await;
        tokio::fs::write(&archive_path, &bytes).await?;

        let name = asset.name.to_ascii_lowercase();
        let extracted = if name.ends_with(".zip") {
            match std::fs::File::open(&archive_path) {
                Ok(file) => match zip::ZipArchive::new(file) {
                    Ok(mut archive) => archive.extract(client_dir).is_ok(),
                    Err(_) => false,
                },
                Err(_) => false,
            }
        } else if cfg!(windows) && name.ends_with(".exe") {
            tokio::fs::copy(
                &archive_path,
                client_dir.join("minecraft-rust.exe"),
            )
            .await
            .is_ok()
        } else if !name.ends_with(".dmg") && !name.ends_with(".pkg") {
            tokio::fs::copy(&archive_path, client_dir.join(&asset.name))
                .await
                .is_ok()
        } else {
            false
        };
        let _ = tokio::fs::remove_file(&archive_path).await;
        if !extracted {
            continue;
        }
        if let Some(executable) = find_executable_recursive(client_dir) {
            if executable_verifies_windows_x64(&executable) {
                return Ok(Some(executable));
            }
        }
    }
    Ok(None)
}

async fn ensure_instance_client(
    state: &theseus::State,
    instance_dir: &Path,
    version: &str,
) -> Result<(PathBuf, PathBuf)> {
    // Auto-clean old/outdated version folders in horizon-client/ using remove_dir_all recursively.
    let root = horizon_client_root(state);
    if root.is_dir() {
        if let Ok(entries) = std::fs::read_dir(&root) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_dir() {
                    if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                        let name = name.trim();
                        if !name.is_empty() && name != version && name != FALLBACK_HORIZON_MINECRAFT_VERSION {
                            #[cfg(windows)]
                            {
                                let _ = std::process::Command::new("attrib")
                                    .arg("-r")
                                    .arg(path.join("*"))
                                    .arg("/s")
                                    .arg("/d")
                                    .stdout(std::process::Stdio::null())
                                    .stderr(std::process::Stdio::null())
                                    .status();
                            }
                            let _ = std::fs::remove_dir_all(&path);
                        }
                    }
                }
            }
        }
    }

    let client_dir = versioned_client_dir(state, version);
    let legacy = instance_dir.join("rust-client");

    if let Some(executable) = cached_executable(&client_dir)
        && link_points_to(&legacy, &client_dir)
    {
        if prepared_resources_dir(&client_dir, version).is_some() {
            return Ok((client_dir, executable));
        }
    }

    let _guard = HORIZON_CACHE_LOCK.lock().await;
    if let Some(executable) = cached_executable(&client_dir)
        && link_points_to(&legacy, &client_dir)
    {
        if prepared_resources_dir(&client_dir, version).is_some() {
            return Ok((client_dir, executable));
        }
    }

    let mut executable = cached_executable(&client_dir)
        .or_else(|| find_executable_recursive(&client_dir));

    let legacy_shared = legacy_shared_client_dir(state);
    if executable.is_none()
        && legacy_shared.is_dir()
        && !path_is_link(&legacy_shared)
    {
        let legacy_lock_version =
            horizon_lock(&legacy_shared).and_then(|lock| lock_version(&lock));
        if legacy_lock_version.as_deref() == Some(version)
            || legacy_lock_version.is_none()
        {
            if find_executable_recursive(&legacy_shared).is_some() {
                if client_dir.exists() {
                    move_dir_contents(&legacy_shared, &client_dir).await?;
                    let _ = tokio::fs::remove_dir_all(&legacy_shared).await;
                } else if tokio::fs::rename(&legacy_shared, &client_dir)
                    .await
                    .is_err()
                {
                    move_dir_contents(&legacy_shared, &client_dir).await?;
                    let _ = tokio::fs::remove_dir_all(&legacy_shared).await;
                }
                executable = cached_executable(&client_dir)
                    .or_else(|| find_executable_recursive(&client_dir));
            }
        }
    }

    if executable.is_none()
        && legacy.is_dir()
        && !path_is_link(&legacy)
        && find_executable_recursive(&legacy).is_some()
    {
        let legacy_lock_version =
            horizon_lock(&legacy).and_then(|lock| lock_version(&lock));
        if legacy_lock_version.as_deref() == Some(version)
            || legacy_lock_version.is_none()
        {
            if client_dir.exists() {
                move_dir_contents(&legacy, &client_dir).await?;
                let _ = tokio::fs::remove_dir_all(&legacy).await;
            } else if tokio::fs::rename(&legacy, &client_dir).await.is_err() {
                move_dir_contents(&legacy, &client_dir).await?;
                let _ = tokio::fs::remove_dir_all(&legacy).await;
            }
            executable = find_executable_recursive(&client_dir);
        }
    }

    if executable.is_none() {
        tokio::fs::create_dir_all(&client_dir).await?;
        executable = download_client_release(&client_dir, version).await?;
        if executable.is_none() {
            return Err(anyhow::anyhow!(
                "no compatible Horizon release found for Minecraft {version}"
            )
            .into());
        }
    }

    if !path_is_link(&legacy) {
        let legacy_local = legacy.join(".local");
        let client_local = client_dir.join(".local");
        if path_present(&legacy_local) && !path_present(&client_local) {
            let _ = tokio::fs::rename(&legacy_local, &client_local).await;
        }
        let legacy_resources = legacy_local.join("horizon-client");
        let client_resources = client_local.join("horizon-client");
        if !has_any_prepared_resources(&client_dir)
            && path_present(&legacy_resources)
        {
            if let Some(parent) = client_resources.parent() {
                let _ = tokio::fs::create_dir_all(parent).await;
            }
            let _ =
                tokio::fs::rename(&legacy_resources, &client_resources).await;
        }
    }

    if !link_points_to(&legacy, &client_dir) {
        remove_path_for_junction(&legacy)?;
        link_directory(&client_dir, &legacy)?;
    }

    let executable = executable.ok_or_else(|| {
        anyhow::anyhow!(
            "no compatible Horizon client release found for Minecraft {version}"
        )
    })?;
    write_executable_marker(&client_dir, &executable);
    Ok((client_dir, executable))
}

#[tauri::command]
pub async fn minecraft_rust_prepare_instance(
    instance_id: String,
) -> Result<PathBuf> {
    let (metadata, instance_dir) = instance_context(&instance_id).await?;
    if metadata.launch_overrides.rust_client.is_none() {
        return Err(anyhow::anyhow!(
            "instance is not a Minecraft Rust instance"
        )
        .into());
    }
    let state = theseus::State::get().await?;
    let version = resolve_instance_version(&metadata);
    let (_, executable) =
        ensure_instance_client(&state, &instance_dir, &version).await?;
    spawn_horizon_resources_prepare(instance_id, version);
    Ok(executable)
}

fn spawn_horizon_resources_prepare(instance_id: String, version: String) {
    tauri::async_runtime::spawn(async move {
        let Ok(state) = theseus::State::get().await else {
            return;
        };
        let Ok(Some(metadata)) = theseus::instance::get(&instance_id).await
        else {
            return;
        };
        let instance_dir = state
            .directories
            .instances_dir()
            .join(&metadata.instance.path);
        let logs_dir =
            state.directories.instance_logs_dir(&metadata.instance.path);
        if tokio::fs::create_dir_all(&logs_dir).await.is_err() {
            return;
        }
        let log_path = logs_dir.join("horizon_prepare.log");
        let Ok(mut log_file) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&log_path)
        else {
            return;
        };
        let header = format!(
            "\n# Horizon resources prepare started at {} for Minecraft {version}\n\n",
            chrono::Local::now().format("%Y-%m-%d %H:%M:%S")
        );
        let _ = log_file.write_all(header.as_bytes());
        let log_file = Arc::new(Mutex::new(log_file));
        let tail = Arc::new(Mutex::new(VecDeque::new()));
        let Ok((client_dir, _)) =
            ensure_instance_client(&state, &instance_dir, &version).await
        else {
            return;
        };
        let selected = metadata.applied_content_set.game_version.trim();
        if !selected.is_empty() && selected != version {
            record_launch_line(
                &instance_id,
                &format!(
                    "Minecraft {selected} is not supported by the installed Horizon client; using Minecraft {version}"
                ),
                &log_file,
                &tail,
            );
        }
        let _ = ensure_horizon_resources(
            &state,
            &client_dir,
            &version,
            &instance_id,
            &log_file,
            &tail,
        )
        .await;
    });
}

type LaunchLogFile = Arc<Mutex<std::fs::File>>;
type LaunchLogTail = Arc<Mutex<VecDeque<String>>>;

fn record_launch_line(
    instance_id: &str,
    line: &str,
    log_file: &LaunchLogFile,
    tail: &LaunchLogTail,
) {
    let line = line.trim_end();
    if line.is_empty() {
        return;
    }
    if let Ok(mut file) = log_file.lock() {
        let _ = file.write_all(line.as_bytes());
        let _ = file.write_all(b"\n");
        let _ = file.flush();
    }
    theseus::logs::push_live_log_line(instance_id, line);
    if let Ok(mut tail) = tail.lock() {
        if tail.len() >= 200 {
            tail.pop_front();
        }
        tail.push_back(line.to_string());
    }
}

fn spawn_launch_log_reader<R>(
    reader: R,
    instance_id: String,
    log_file: LaunchLogFile,
    tail: LaunchLogTail,
) where
    R: std::io::Read + Send + 'static,
{
    std::thread::spawn(move || {
        let reader = std::io::BufReader::new(reader);
        for line in reader.lines() {
            match line {
                Ok(line) => {
                    record_launch_line(&instance_id, &line, &log_file, &tail)
                }
                Err(_) => break,
            }
        }
    });
}

fn sanitize_horizon_player_name(name: &str) -> Option<String> {
    let cleaned: String = name
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_')
        .take(16)
        .collect();
    if cleaned.len() >= 3 {
        Some(cleaned)
    } else {
        None
    }
}

fn is_prepare_executable_name(path: &Path) -> bool {
    let Some(name) = path.file_name().map(|name| name.to_string_lossy().to_lowercase()) else {
        return false;
    };
    name.starts_with("horizon-prepare")
        && if cfg!(windows) {
            name.ends_with(".exe")
        } else {
            !name.contains('.')
        }
}

fn find_prepare_executable(dir: &Path) -> Option<PathBuf> {
    find_prepare_executable_recursive(dir, 3)
}

fn find_prepare_executable_recursive(dir: &Path, max_depth: usize) -> Option<PathBuf> {
    let mut stack = vec![(dir.to_path_buf(), 0usize)];
    let mut candidates = Vec::new();
    while let Some((current, depth)) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&current) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_file() {
                if is_prepare_executable_name(&path) {
                    candidates.push(path);
                }
                continue;
            }
            if path.is_dir() && depth < max_depth {
                let skip = path
                    .file_name()
                    .and_then(|name| name.to_str())
                    .is_some_and(|name| {
                        matches!(name, ".local" | "logs" | "saves" | "screenshots" | "crash-reports")
                    });
                if !skip {
                    stack.push((path, depth + 1));
                }
            }
        }
    }
    candidates.sort_by_key(|path| {
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        let depth = path.components().count();
        let exact = if name == "horizon-prepare.exe" || name == "horizon-prepare" { 0 } else { 1 };
        (exact, depth)
    });
    candidates.into_iter().next()
}

async fn find_prepare_executable_for_version(
    state: &theseus::State,
    client_dir: &Path,
    version: &str,
    instance_id: &str,
    log_file: &LaunchLogFile,
    tail: &LaunchLogTail,
) -> Result<Option<PathBuf>> {
    if let Some(prepare) = find_prepare_executable(client_dir) {
        return Ok(Some(prepare));
    }

    let mut candidates = Vec::new();
    for candidate in [
        FALLBACK_HORIZON_MINECRAFT_VERSION,
        "26.3",
        "26.2",
        "26.1.2",
        "26.1.1",
        "26.1",
    ] {
        if candidate != version && !candidates.iter().any(|v: &String| v == candidate) {
            candidates.push(candidate.to_string());
        }
    }

    // Prefer already-installed neighbor versions first (recursive search inside each version dir).
    for candidate in &candidates {
        let candidate_dir = versioned_client_dir(state, candidate);
        if let Some(prepare) = find_prepare_executable(&candidate_dir) {
            record_launch_line(
                instance_id,
                &format!(
                    "Using horizon-prepare from Minecraft {} client for {}: {}",
                    candidate,
                    version,
                    prepare.display()
                ),
                log_file,
                tail,
            );
            return Ok(Some(prepare));
        }
    }

    // Also scan the whole horizon-client root (covers nested layouts / unknown version folders).
    let root = horizon_client_root(state);
    if let Some(prepare) = find_prepare_executable(&root) {
        record_launch_line(
            instance_id,
            &format!(
                "Using horizon-prepare found under Horizon root for Minecraft {}: {}",
                version,
                prepare.display()
            ),
            log_file,
            tail,
        );
        return Ok(Some(prepare));
    }

    // Fallback: ensure the latest known client (26.3) is installed, then use its prepare tool.
    let fallback = FALLBACK_HORIZON_MINECRAFT_VERSION.to_string();
    let fallback_dir = versioned_client_dir(state, &fallback);
    let mut prepare = find_prepare_executable(&fallback_dir);
    if prepare.is_none() {
        record_launch_line(
            instance_id,
            &format!(
                "horizon-prepare not found for Minecraft {version}; downloading Horizon {fallback} bundle to obtain horizon-prepare.exe"
            ),
            log_file,
            tail,
        );
        tokio::fs::create_dir_all(&fallback_dir).await?;
        // Download the fallback Horizon client (contains horizon-prepare.exe) into meta/horizon-client/26.3.
        // Ignore the returned game executable; we only need prepare.
        let _ = download_client_release(&fallback_dir, &fallback).await;
        prepare = find_prepare_executable(&fallback_dir)
            .or_else(|| find_prepare_executable(&root));
        if let Some(found) = &prepare {
            record_launch_line(
                instance_id,
                &format!(
                    "Using fallback horizon-prepare from {}: {}",
                    fallback,
                    found.display()
                ),
                log_file,
                tail,
            );
        }
    }
    Ok(prepare)
}

fn dir_has_any_file(dir: &Path) -> bool {
    let mut stack = vec![dir.to_path_buf()];
    while let Some(current) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&current) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_file() {
                return true;
            }
            if path.is_dir() {
                stack.push(path);
            }
        }
    }
    false
}

fn horizon_resources_root(client_dir: &Path) -> PathBuf {
    client_dir.join(".local").join("horizon-client")
}

fn horizon_resources_dir(client_dir: &Path, version: &str) -> PathBuf {
    horizon_resources_root(client_dir).join(version)
}

fn has_any_prepared_resources(client_dir: &Path) -> bool {
    std::fs::read_dir(horizon_resources_root(client_dir)).is_ok_and(|entries| {
        entries.flatten().any(|entry| {
            let path = entry.path();
            path.is_dir() && dir_has_any_file(&path)
        })
    })
}

fn dir_is_fully_prepared(dir: &Path) -> bool {
    if !dir.is_dir() {
        return false;
    }
    // Check if the directory has substantial content (more than 1 entry or total size > 1MB)
    // or contains typical Horizon/Minecraft resource subdirectories like assets/data/manifest.json.
    let mut count = 0usize;
    let mut total_size = 0u64;
    let mut has_asset_or_data = false;
    let mut stack = vec![dir.to_path_buf()];
    while let Some(current) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&current) else {
            continue;
        };
        for entry in entries.flatten() {
            count += 1;
            let path = entry.path();
            if let Ok(meta) = entry.metadata() {
                if meta.is_file() {
                    total_size += meta.len();
                } else if meta.is_dir() {
                    let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
                    if matches!(name.as_str(), "assets" | "data" | "libraries") {
                        has_asset_or_data = true;
                    }
                    stack.push(path);
                }
            }
        }
    }
    has_asset_or_data || count > 5 || total_size > 1024 * 1024
}

fn prepared_resources_dir(client_dir: &Path, version: &str) -> Option<PathBuf> {
    let resources = horizon_resources_dir(client_dir, version);
    if resources.is_dir() && dir_is_fully_prepared(&resources) {
        return Some(resources);
    }
    // If incomplete or empty (e.g. interrupted prepare), clean it up.
    if resources.is_dir() {
        let _ = std::fs::remove_dir_all(&resources);
    }
    None
}

fn expected_horizon_resource_versions(version: &str) -> Vec<String> {
    let mut versions = Vec::new();
    for candidate in [
        FALLBACK_HORIZON_MINECRAFT_VERSION,
        "26.3",
        "26.2",
        "26.1.2",
        "26.1.1",
        "26.1",
        version,
    ] {
        let candidate = candidate.trim();
        if !candidate.is_empty() && !versions.iter().any(|known| known == candidate) {
            versions.push(candidate.to_string());
        }
    }
    versions
}

fn ensure_horizon_resource_alias(
    resources_root: &Path,
    alias: &str,
    target: &Path,
) -> Result<()> {
    let alias = alias.trim();
    if alias.is_empty() {
        return Ok(());
    }
    let link = resources_root.join(alias);
    if link == target {
        return Ok(());
    }
    if path_present(&link) {
        remove_path_for_junction(&link)?;
    }
    if let Some(parent) = link.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::create_dir_all(target)?;
    copy_dir_contents_recursive(target, &link)?;
    Ok(())
}

fn ensure_horizon_resource_aliases(
    client_dir: &Path,
    version: &str,
    resources: &Path,
) -> Result<PathBuf> {
    let resources_root = horizon_resources_root(client_dir);
    std::fs::create_dir_all(&resources_root)?;

    let canonical = if dir_has_any_file(resources) {
        resources.to_path_buf()
    } else {
        prepared_resources_dir(client_dir, version)
            .or_else(|| prepared_resources_dir(client_dir, FALLBACK_HORIZON_MINECRAFT_VERSION))
            .unwrap_or_else(|| resources.to_path_buf())
    };

    for alias in expected_horizon_resource_versions(version) {
        ensure_horizon_resource_alias(&resources_root, &alias, &canonical)?;
    }

    // If the client hardcodes 26.3 but files were prepared under the selected version
    // (or vice versa), make sure the 26.3 path exists as a real/junction path.
    let expected_26_3 = resources_root.join(FALLBACK_HORIZON_MINECRAFT_VERSION);
    if !path_present(&expected_26_3) {
        ensure_horizon_resource_alias(
            &resources_root,
            FALLBACK_HORIZON_MINECRAFT_VERSION,
            &canonical,
        )?;
    }

    Ok(canonical)
}

fn ensure_horizon_resource_aliases_in_roots(
    roots: &[PathBuf],
    version: &str,
    canonical_resources: &Path,
) -> Result<()> {
    for root in roots {
        let resources_root = horizon_resources_root(root);
        std::fs::create_dir_all(&resources_root)?;
        for alias in expected_horizon_resource_versions(version) {
            ensure_horizon_resource_alias(&resources_root, &alias, canonical_resources)?;
        }
    }
    Ok(())
}

fn prepared_marker(client_dir: &Path, version: &str) -> PathBuf {
    client_dir
        .join(".local")
        .join(format!(".prepared-{version}"))
}

fn legacy_prepared_marker(client_dir: &Path) -> PathBuf {
    client_dir.join(".local").join(".prepared")
}

fn write_prepared_marker(client_dir: &Path, version: &str, resources: &Path) {
    let marker = prepared_marker(client_dir, version);
    if let Some(parent) = marker.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(marker, format!("{}\n", resources.display()));
}

fn versioned_marked_resources_dir(
    client_dir: &Path,
    version: &str,
) -> Option<PathBuf> {
    let marker = prepared_marker(client_dir, version);
    let resources = PathBuf::from(std::fs::read_to_string(marker).ok()?.trim());
    if resources.file_name().and_then(|name| name.to_str()) != Some(version)
        || !resources.is_dir()
        || !dir_has_any_file(&resources)
    {
        return None;
    }
    Some(resources)
}

fn marked_resources_dir(client_dir: &Path, version: &str) -> Option<PathBuf> {
    if let Some(resources) = versioned_marked_resources_dir(client_dir, version)
    {
        return Some(resources);
    }
    let legacy = legacy_prepared_marker(client_dir);
    let resources = PathBuf::from(std::fs::read_to_string(legacy).ok()?.trim());
    if resources.file_name().and_then(|name| name.to_str()) != Some(version)
        || !resources.is_dir()
        || !dir_has_any_file(&resources)
    {
        return None;
    }
    write_prepared_marker(client_dir, version, &resources);
    Some(resources)
}

fn horizon_lock(client_dir: &Path) -> Option<serde_json::Value> {
    let text =
        std::fs::read_to_string(client_dir.join("research-lock.json")).ok()?;
    serde_json::from_str(&text).ok()
}

fn horizon_lock_path(client_dir: &Path) -> PathBuf {
    client_dir.join("research-lock.json")
}

fn read_json_file(path: &Path) -> Option<serde_json::Value> {
    let text = std::fs::read_to_string(path).ok()?;
    serde_json::from_str(&text).ok()
}

fn embedded_research_lock_template() -> Option<serde_json::Value> {
    serde_json::from_str(EMBEDDED_RESEARCH_LOCK_TEMPLATE).ok()
}

fn is_plausible_research_lock_template(lock: &serde_json::Value) -> bool {
    lock.get("minecraft").is_some()
}

async fn fetch_remote_research_lock_template() -> Option<(String, serde_json::Value)> {
    for url in HORIZON_RESEARCH_LOCK_URLS {
        let Ok(response) = http_client().get(*url).send().await else {
            continue;
        };
        if !response.status().is_success() {
            continue;
        }
        let Ok(bytes) = response.bytes().await else {
            continue;
        };
        let Ok(lock) = serde_json::from_slice::<serde_json::Value>(&bytes) else {
            continue;
        };
        if is_plausible_research_lock_template(&lock) {
            return Some(((*url).to_string(), lock));
        }
    }
    None
}

fn json_object_set_string(obj: &mut serde_json::Map<String, serde_json::Value>, key: &str, value: String) {
    obj.insert(key.to_string(), serde_json::Value::String(value));
}

fn patch_lock_download_entry(
    lock: &mut serde_json::Value,
    pointer: &str,
    url: Option<&str>,
    sha1: Option<&str>,
    size: Option<u64>,
) {
    let Some(url) = url else { return };
    let Some(target) = lock.pointer_mut(pointer) else { return };
    if let Some(obj) = target.as_object_mut() {
        json_object_set_string(obj, "url", url.to_string());
        if let Some(sha1) = sha1 {
            json_object_set_string(obj, "sha1", sha1.to_string());
        }
        if let Some(size) = size {
            obj.insert("size".to_string(), serde_json::json!(size));
        }
    }
}

fn upsert_lock_version_pin(lock: &mut serde_json::Value, version: &str, pin: serde_json::Value) {
    let Some(root) = lock.as_object_mut() else { return };
    let Some(minecraft) = root.get_mut("minecraft").and_then(|v| v.as_object_mut()) else { return };

    if let Some(versions) = minecraft.get_mut("versions") {
        match versions {
            serde_json::Value::Object(map) => {
                map.insert(version.to_string(), pin.clone());
                return;
            }
            serde_json::Value::Array(items) => {
                let mut replaced = false;
                for item in items.iter_mut() {
                    let id = item.get("version").or_else(|| item.get("id")).and_then(|v| v.as_str());
                    if id == Some(version) {
                        *item = pin.clone();
                        replaced = true;
                        break;
                    }
                }
                if !replaced {
                    items.push(pin);
                }
                return;
            }
            _ => {}
        }
    }

    // Fallback shape: store as minecraft.version + minecraft.manifest_sha1-like fields by merging pin.
    if let Some(pin_obj) = pin.as_object() {
        for (k, v) in pin_obj {
            minecraft.insert(k.clone(), v.clone());
        }
    }
}

fn build_research_lock_for_version(
    template: &serde_json::Value,
    version: &str,
    manifest_bytes: &[u8],
    manifest: &serde_json::Value,
    manifest_source_url: Option<&str>,
) -> Option<serde_json::Value> {
    let mut lock = template.clone();
    let root = lock.as_object_mut()?;
    let minecraft = root.get_mut("minecraft")?.as_object_mut()?;

    minecraft.insert("version".to_string(), serde_json::Value::String(version.to_string()));
    if minecraft.contains_key("id") {
        minecraft.insert("id".to_string(), serde_json::Value::String(version.to_string()));
    }

    let manifest_sha1 = sha1_hex(manifest_bytes);
    minecraft.insert(
        "manifest_sha1".to_string(),
        serde_json::Value::String(manifest_sha1.clone()),
    );
    minecraft.insert(
        "accepted_manifest_sha1".to_string(),
        serde_json::json!([manifest_sha1]),
    );
    if let Some(url) = manifest_source_url {
        minecraft.insert("manifest_url".to_string(), serde_json::Value::String(url.to_string()));
    }

    // Common direct fields used by some Horizon builds.
    if let Some(url) = manifest.pointer("/downloads/client/url").and_then(|v| v.as_str()) {
        minecraft.insert("client_url".to_string(), serde_json::Value::String(url.to_string()));
    }
    if let Some(sha1) = manifest.pointer("/downloads/client/sha1").and_then(|v| v.as_str()) {
        minecraft.insert("client_sha1".to_string(), serde_json::Value::String(sha1.to_string()));
    }
    if let Some(size) = manifest.pointer("/downloads/client/size").and_then(|v| v.as_u64()) {
        minecraft.insert("client_size".to_string(), serde_json::json!(size));
    }
    if let Some(url) = manifest.pointer("/downloads/server/url").and_then(|v| v.as_str()) {
        minecraft.insert("server_url".to_string(), serde_json::Value::String(url.to_string()));
    }
    if let Some(sha1) = manifest.pointer("/downloads/server/sha1").and_then(|v| v.as_str()) {
        minecraft.insert("server_sha1".to_string(), serde_json::Value::String(sha1.to_string()));
    }
    if let Some(size) = manifest.pointer("/downloads/server/size").and_then(|v| v.as_u64()) {
        minecraft.insert("server_size".to_string(), serde_json::json!(size));
    }

    // Nested download shapes.
    patch_lock_download_entry(
        &mut lock,
        "/minecraft/downloads/client",
        manifest.pointer("/downloads/client/url").and_then(|v| v.as_str()),
        manifest.pointer("/downloads/client/sha1").and_then(|v| v.as_str()),
        manifest.pointer("/downloads/client/size").and_then(|v| v.as_u64()),
    );
    patch_lock_download_entry(
        &mut lock,
        "/minecraft/downloads/server",
        manifest.pointer("/downloads/server/url").and_then(|v| v.as_str()),
        manifest.pointer("/downloads/server/sha1").and_then(|v| v.as_str()),
        manifest.pointer("/downloads/server/size").and_then(|v| v.as_u64()),
    );
    patch_lock_download_entry(
        &mut lock,
        "/minecraft/client",
        manifest.pointer("/downloads/client/url").and_then(|v| v.as_str()),
        manifest.pointer("/downloads/client/sha1").and_then(|v| v.as_str()),
        manifest.pointer("/downloads/client/size").and_then(|v| v.as_u64()),
    );
    patch_lock_download_entry(
        &mut lock,
        "/minecraft/server",
        manifest.pointer("/downloads/server/url").and_then(|v| v.as_str()),
        manifest.pointer("/downloads/server/sha1").and_then(|v| v.as_str()),
        manifest.pointer("/downloads/server/size").and_then(|v| v.as_u64()),
    );

    // Also add/update version pin entry when templates use a versions map/list.
    let mut pin = serde_json::json!({
        "version": version,
        "id": version,
        "manifest_sha1": manifest_sha1,
        "manifest_url": manifest_source_url,
        "client": {
            "url": manifest.pointer("/downloads/client/url").and_then(|v| v.as_str()),
            "sha1": manifest.pointer("/downloads/client/sha1").and_then(|v| v.as_str()),
            "size": manifest.pointer("/downloads/client/size").and_then(|v| v.as_u64()),
        },
        "server": {
            "url": manifest.pointer("/downloads/server/url").and_then(|v| v.as_str()),
            "sha1": manifest.pointer("/downloads/server/sha1").and_then(|v| v.as_str()),
            "size": manifest.pointer("/downloads/server/size").and_then(|v| v.as_u64()),
        }
    });
    if let Some(obj) = pin.as_object_mut() {
        if manifest_source_url.is_none() {
            obj.remove("manifest_url");
        }
    }
    upsert_lock_version_pin(&mut lock, version, pin);

    Some(lock)
}

async fn ensure_research_lock_for_version(
    state: &theseus::State,
    client_dir: &Path,
    version: &str,
    instance_id: &str,
    log_file: &LaunchLogFile,
    tail: &LaunchLogTail,
) -> Result<Option<serde_json::Value>> {
    let lock_path = horizon_lock_path(client_dir);
    if let Some(lock) = read_json_file(&lock_path) {
        if lock_version_pin(&lock, version).is_some()
            || lock_version(&lock).as_deref() == Some(version)
        {
            return Ok(Some(lock));
        }
        // Existing lock but wrong version: fall through and regenerate from template/manifest.
    }

    // Find template lock: prefer 26.3 local, then any installed sibling, then remote GitHub raw, then embedded.
    let mut template: Option<(String, serde_json::Value)> = None;
    let mut candidates =
        vec![FALLBACK_HORIZON_MINECRAFT_VERSION.to_string(), "26.3".to_string()];
    for c in ["26.2", "26.1.2", "26.1.1", "26.1"] {
        if c != version {
            candidates.push(c.to_string());
        }
    }
    for candidate in &candidates {
        let p = versioned_client_dir(state, candidate).join("research-lock.json");
        if let Some(lock) = read_json_file(&p) {
            if is_plausible_research_lock_template(&lock) {
                template = Some((format!("local {candidate}"), lock));
                break;
            }
        }
    }
    if template.is_none() {
        // Try downloading/ensuring 26.3 bundle (contains research-lock.json in some distributions) then read it.
        let fallback = FALLBACK_HORIZON_MINECRAFT_VERSION.to_string();
        let fallback_dir = versioned_client_dir(state, &fallback);
        let fallback_lock = fallback_dir.join("research-lock.json");
        if !fallback_lock.is_file() {
            record_launch_line(
                instance_id,
                &format!(
                    "research-lock.json missing for {version}; fetching Horizon {fallback} bundle/template for lock"
                ),
                log_file,
                tail,
            );
            let _ = tokio::fs::create_dir_all(&fallback_dir).await;
            let _ = download_client_release(&fallback_dir, &fallback).await;
        }
        if let Some(lock) = read_json_file(&fallback_lock) {
            if is_plausible_research_lock_template(&lock) {
                template = Some((format!("local {fallback} bundle"), lock));
            }
        }
    }
    if template.is_none() {
        record_launch_line(
            instance_id,
            &format!("Downloading research-lock.json template from GitHub for Minecraft {version}"),
            log_file,
            tail,
        );
        if let Some((url, lock)) = fetch_remote_research_lock_template().await {
            // Cache remote template under 26.3 for offline/future use.
            let fallback_dir =
                versioned_client_dir(state, FALLBACK_HORIZON_MINECRAFT_VERSION);
            let _ = tokio::fs::create_dir_all(&fallback_dir).await;
            let _ = tokio::fs::write(
                fallback_dir.join("research-lock.json"),
                serde_json::to_vec_pretty(&lock).unwrap_or_default(),
            )
            .await;
            template = Some((format!("GitHub {url}"), lock));
        }
    }
    if template.is_none() {
        if let Some(lock) = embedded_research_lock_template() {
            record_launch_line(
                instance_id,
                &format!("Using embedded research-lock.json template for Minecraft {version}"),
                log_file,
                tail,
            );
            template = Some(("embedded template".to_string(), lock));
        }
    }

    let Some((template_source, template_lock)) = template else {
        return Ok(None);
    };

    let Some((manifest_bytes, manifest, manifest_url)) =
        fetch_mojang_piston_manifest_with_url(version).await
    else {
        return Ok(None);
    };
    let Some(mut generated) = build_research_lock_for_version(
        &template_lock,
        version,
        &manifest_bytes,
        &manifest,
        Some(&manifest_url),
    ) else {
        return Ok(None);
    };

    // Preserve template metadata keys outside minecraft when possible (already cloned), but make sure minecraft exists.
    if generated.get("minecraft").is_none() {
        generated = template_lock;
    }
    if !is_plausible_research_lock_template(&generated) {
        return Ok(None);
    }

    if let Some(parent) = lock_path.parent() {
        tokio::fs::create_dir_all(parent).await?;
    }
    tokio::fs::write(&lock_path, serde_json::to_vec_pretty(&generated)?).await?;
    record_launch_line(
        instance_id,
        &format!(
            "Generated research-lock.json for Minecraft {version} from {template_source} (Mojang manifest: {manifest_url})"
        ),
        log_file,
        tail,
    );
    Ok(Some(generated))
}

fn lock_string<'a>(
    lock: &'a serde_json::Value,
    pointer: &str,
) -> Option<&'a str> {
    lock.pointer(pointer).and_then(|value| value.as_str())
}

async fn fetch_version_manifest(
    version: &str,
    sha1: &str,
) -> Option<(Vec<u8>, serde_json::Value)> {
    let url = format!(
        "https://piston-meta.mojang.com/v1/packages/{sha1}/{version}.json"
    );
    let response = http_client().get(&url).send().await.ok()?;
    if !response.status().is_success() {
        return None;
    }
    let bytes = response.bytes().await.ok()?;
    let value = serde_json::from_slice(&bytes).ok()?;
    Some((bytes.to_vec(), value))
}

fn library_artifact(lib: &serde_json::Value) -> Option<(&str, &str)> {
    let artifact = lib.pointer("/downloads/artifact")?;
    let path = artifact.get("path")?.as_str()?;
    let url = artifact.get("url")?.as_str()?;
    Some((path, url))
}

fn library_rule_matches(rule: &serde_json::Value) -> bool {
    if let Some(os) = rule.get("os") {
        if let Some(name) = os.get("name").and_then(|v| v.as_str()) {
            if name != "windows" {
                return false;
            }
        }
        if let Some(arch) = os.get("arch").and_then(|v| v.as_str()) {
            if !matches!(arch, "x86_64" | "amd64" | "x64") {
                return false;
            }
        }
    }
    true
}

fn library_applies(lib: &serde_json::Value) -> bool {
    let Some(rules) = lib.get("rules").and_then(|v| v.as_array()) else {
        return true;
    };
    if rules.is_empty() {
        return true;
    }
    for rule in rules {
        if library_rule_matches(rule) {
            return rule.get("action").and_then(|v| v.as_str())
                == Some("allow");
        }
    }
    false
}

fn manifest_libraries(manifest: &serde_json::Value) -> Vec<&serde_json::Value> {
    manifest
        .get("libraries")
        .and_then(|v| v.as_array())
        .map(|libs| {
            libs.iter()
                .filter(|lib| library_applies(lib))
                .filter(|lib| library_artifact(lib).is_some())
                .collect()
        })
        .unwrap_or_default()
}

async fn fetch_mojang_piston_manifest_with_url(
    version: &str,
) -> Option<(Vec<u8>, serde_json::Value, String)> {
    let index_url = "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json";
    let index_response = http_client().get(index_url).send().await.ok()?;
    if !index_response.status().is_success() {
        return None;
    }
    let index: serde_json::Value = index_response.json().await.ok()?;
    let version_url = index
        .get("versions")
        .and_then(|v| v.as_array())?
        .iter()
        .find(|entry| entry.get("id").and_then(|v| v.as_str()) == Some(version))
        .and_then(|entry| entry.get("url"))
        .and_then(|v| v.as_str())?
        .to_string();

    let response = http_client().get(&version_url).send().await.ok()?;
    if !response.status().is_success() {
        return None;
    }
    let bytes = response.bytes().await.ok()?;
    let value = serde_json::from_slice(&bytes).ok()?;
    Some((bytes.to_vec(), value, version_url))
}

async fn fetch_mojang_piston_manifest(
    version: &str,
) -> Option<(Vec<u8>, serde_json::Value)> {
    let (bytes, value, _url) = fetch_mojang_piston_manifest_with_url(version).await?;
    Some((bytes, value))
}

fn manifest_looks_usable_for_prepare(manifest: &serde_json::Value) -> bool {
    manifest
        .pointer("/downloads/client/url")
        .and_then(|v| v.as_str())
        .is_some()
        && manifest
            .get("libraries")
            .and_then(|v| v.as_array())
            .is_some_and(|libs| !libs.is_empty())
}

async fn choose_version_manifest(
    client_dir: &Path,
    pin: &serde_json::Value,
    version: &str,
    libraries_dir: &Path,
    instance_id: &str,
    log_file: &LaunchLogFile,
    tail: &LaunchLogTail,
) -> Result<Option<(String, PathBuf, serde_json::Value)>> {
    if version.is_empty() {
        return Ok(None);
    }
    let mut shas = Vec::new();
    if let Some(sha) = pin.get("manifest_sha1").and_then(|v| v.as_str()) {
        shas.push(sha.to_string());
    }
    if let Some(accepted) =
        pin.get("accepted_manifest_sha1").and_then(|v| v.as_array())
    {
        for sha in accepted.iter().filter_map(|v| v.as_str()) {
            if !shas.iter().any(|known| known == sha) {
                shas.push(sha.to_string());
            }
        }
    }

    let mut best: Option<(usize, Vec<u8>, serde_json::Value)> = None;
    for sha in shas {
        let Some((raw, manifest)) = fetch_version_manifest(version, &sha).await
        else {
            continue;
        };
        let mut present = 0usize;
        for lib in manifest_libraries(&manifest) {
            if let Some((rel, _)) = library_artifact(lib) {
                if libraries_dir.join(rel).is_file() {
                    present += 1;
                }
            }
        }
        record_launch_line(
            instance_id,
            &format!(
                "Minecraft {version} manifest {sha}: {present} libraries already present"
            ),
            log_file,
            tail,
        );
        let replace = match &best {
            None => true,
            Some((score, _, _)) => present > *score,
        };
        if replace {
            best = Some((present, raw, manifest));
        }
    }

    // Fallback: resolve selected version directly from Mojang's official piston-meta.
    // This is important for versions like 26.1.2/26.2 when the lock SHA list is stale/missing.
    if best.is_none() {
        if let Some((raw, manifest)) = fetch_mojang_piston_manifest(version).await {
            if manifest_looks_usable_for_prepare(&manifest) {
                record_launch_line(
                    instance_id,
                    &format!("Using Mojang piston-meta manifest for Minecraft {version}"),
                    log_file,
                    tail,
                );
                best = Some((0, raw, manifest));
            }
        }
    }

    let Some((_, raw, manifest)) = best else {
        return Ok(None);
    };
    let manifest_path = client_dir
        .join(".local")
        .join("minecraft")
        .join(version)
        .join("manifest.json");
    if let Some(parent) = manifest_path.parent() {
        tokio::fs::create_dir_all(parent).await?;
    }
    tokio::fs::write(&manifest_path, &raw).await?;
    Ok(Some((version.to_string(), manifest_path, manifest)))
}

fn sha1_hex(bytes: &[u8]) -> String {
    use sha1::Digest;
    let mut hasher = sha1::Sha1::new();
    hasher.update(bytes);
    let digest = hasher.finalize();
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

fn file_sha1_hex(path: &Path) -> Option<String> {
    let bytes = std::fs::read(path).ok()?;
    Some(sha1_hex(&bytes))
}

async fn download_bytes_with_retry(url: &str) -> Result<Vec<u8>> {
    let mut last_error: Option<anyhow::Error> = None;
    for attempt in 1..=5 {
        let result: Result<Vec<u8>> = async {
            let response = http_client().get(url).send().await?;
            if !response.status().is_success() {
                return Err(anyhow::anyhow!(
                    "download failed for {url}: {}",
                    response.status()
                )
                .into());
            }
            let bytes = response.bytes().await?;
            Ok(bytes.to_vec())
        }
        .await;

        match result {
            Ok(bytes) => return Ok(bytes),
            Err(err) => {
                last_error = Some(anyhow::anyhow!("{err:?}"));
                if attempt < 5 {
                    tokio::time::sleep(std::time::Duration::from_secs(2)).await;
                }
            }
        }
    }

    Err(last_error.unwrap_or_else(|| anyhow::anyhow!("download failed for {url}")).into())
}

async fn ensure_horizon_parity_test_sources(
    client_dir: &Path,
    instance_id: &str,
    log_file: &LaunchLogFile,
    tail: &LaunchLogTail,
) -> Result<()> {
    // horizon-prepare (release 26.3) compiles exporter parity tests from local sources.
    // On clean installs mods/horizon/src/test can be missing, causing os error 3.
    const TREE_PREFIX: &str = "mods/horizon/src/test/";
    const REQUIRED_DIR: &str = "mods/horizon/src/test/java/dev/horizonlab/parity";

    let tree_url =
        "https://api.github.com/repos/horizon-rust/horizon/git/trees/main?recursive=1";
    let tree_bytes = match download_bytes_with_retry(tree_url).await {
        Ok(bytes) => bytes,
        Err(err) => {
            record_launch_line(
                instance_id,
                &format!("Warning: failed to fetch Horizon source tree: {err:?}"),
                log_file,
                tail,
            );
            let _ = tokio::fs::create_dir_all(client_dir.join(REQUIRED_DIR)).await;
            return Ok(());
        }
    };

    let tree: serde_json::Value = match serde_json::from_slice(&tree_bytes) {
        Ok(tree) => tree,
        Err(err) => {
            record_launch_line(
                instance_id,
                &format!("Warning: invalid Horizon source tree response: {err}"),
                log_file,
                tail,
            );
            let _ = tokio::fs::create_dir_all(client_dir.join(REQUIRED_DIR)).await;
            return Ok(());
        }
    };

    if tree
        .get("truncated")
        .and_then(|value| value.as_bool())
        .unwrap_or(false)
    {
        record_launch_line(
            instance_id,
            "Warning: Horizon source tree response was truncated",
            log_file,
            tail,
        );
    }

    let Some(items) = tree.get("tree").and_then(|value| value.as_array()) else {
        let _ = tokio::fs::create_dir_all(client_dir.join(REQUIRED_DIR)).await;
        return Ok(());
    };

    let mut downloaded = 0usize;
    let mut missing = 0usize;
    for item in items {
        let Some(path) = item.get("path").and_then(|value| value.as_str()) else {
            continue;
        };
        if !path.starts_with(TREE_PREFIX)
            || item.get("type").and_then(|value| value.as_str()) != Some("blob")
        {
            continue;
        }

        let destination = client_dir.join(path.replace('/', std::path::MAIN_SEPARATOR_STR));
        if destination.is_file() {
            continue;
        }
        missing += 1;
        if let Some(parent) = destination.parent() {
            let _ = tokio::fs::create_dir_all(parent).await;
        }

        let raw_url = format!("https://raw.githubusercontent.com/horizon-rust/horizon/main/{path}");
        match download_bytes_with_retry(&raw_url).await {
            Ok(bytes) => {
                if tokio::fs::write(&destination, &bytes).await.is_ok() {
                    downloaded += 1;
                }
            }
            Err(err) => {
                record_launch_line(
                    instance_id,
                    &format!("Warning: failed to download Horizon test source {path}: {err:?}"),
                    log_file,
                    tail,
                );
            }
        }
    }

    let _ = tokio::fs::create_dir_all(client_dir.join(REQUIRED_DIR)).await;
    record_launch_line(
        instance_id,
        &format!("Horizon parity test sources ready ({downloaded}/{missing} missing files downloaded)"),
        log_file,
        tail,
    );
    Ok(())
}

async fn download_to_file_verified(
    url: &str,
    target: &Path,
    expected_sha1: Option<&str>,
) -> Result<()> {
    if let Some(parent) = target.parent() {
        tokio::fs::create_dir_all(parent).await?;
    }
    if target.is_file() {
        match expected_sha1 {
            Some(expected) if !expected.trim().is_empty() => {
                if file_sha1_hex(target).as_deref() == Some(expected) {
                    return Ok(());
                }
                let _ = tokio::fs::remove_file(target).await;
            }
            _ => return Ok(()),
        }
    }

    let bytes = download_bytes_with_retry(url).await?;
    if let Some(expected) = expected_sha1.filter(|s| !s.trim().is_empty()) {
        let actual = sha1_hex(&bytes);
        if actual != expected {
            return Err(anyhow::anyhow!(
                "sha1 mismatch for {url}: expected {expected}, got {actual}"
            )
            .into());
        }
    }
    tokio::fs::write(target, &bytes).await?;
    Ok(())
}

async fn download_to_file(url: &str, target: &Path) -> Result<()> {
    download_to_file_verified(url, target, None).await
}

fn library_classifier_artifacts(lib: &serde_json::Value) -> Vec<(String, String, Option<String>)> {
    let mut out = Vec::new();
    let Some(classifiers) = lib.pointer("/downloads/classifiers").and_then(|v| v.as_object()) else {
        return out;
    };
    // Windows natives/classifiers. Keep this permissive but Windows-focused.
    let preferred = [
        "natives-windows",
        "natives-windows-x86_64",
        "natives-windows-x64",
        "natives-windows-arm64",
    ];
    for key in preferred {
        if let Some(artifact) = classifiers.get(key) {
            let (Some(path), Some(url)) = (artifact.get("path").and_then(|v| v.as_str()), artifact.get("url").and_then(|v| v.as_str())) else {
                continue;
            };
            let sha1 = artifact.get("sha1").and_then(|v| v.as_str()).map(|s| s.to_string());
            out.push((path.to_string(), url.to_string(), sha1));
        }
    }
    // Also include any other windows classifier if present.
    for (key, artifact) in classifiers {
        if !key.to_ascii_lowercase().contains("windows") {
            continue;
        }
        let (Some(path), Some(url)) = (artifact.get("path").and_then(|v| v.as_str()), artifact.get("url").and_then(|v| v.as_str())) else {
            continue;
        };
        if out.iter().any(|(p, _, _)| p == path) {
            continue;
        }
        let sha1 = artifact.get("sha1").and_then(|v| v.as_str()).map(|s| s.to_string());
        out.push((path.to_string(), url.to_string(), sha1));
    }
    out
}

async fn ensure_horizon_libraries(
    manifest: &serde_json::Value,
    libraries_dir: &Path,
    instance_id: &str,
    log_file: &LaunchLogFile,
    tail: &LaunchLogTail,
) -> Result<usize> {
    let mut downloaded = 0usize;
    for lib in manifest_libraries(manifest) {
        if let Some((rel, url)) = library_artifact(lib) {
            let target = libraries_dir.join(rel);
            let sha1 = lib.pointer("/downloads/artifact/sha1").and_then(|v| v.as_str());
            let needs = if target.is_file() {
                match sha1.filter(|s| !s.trim().is_empty()) {
                    Some(expected) => file_sha1_hex(&target).as_deref() != Some(expected),
                    None => false,
                }
            } else {
                true
            };
            if needs {
                record_launch_line(
                    instance_id,
                    &format!("Downloading Minecraft library {rel}"),
                    log_file,
                    tail,
                );
                download_to_file_verified(url, &target, sha1).await?;
                downloaded += 1;
            }
        }

        for (rel, url, sha1) in library_classifier_artifacts(lib) {
            let target = libraries_dir.join(&rel);
            let needs = if target.is_file() {
                match sha1.as_deref().filter(|s| !s.trim().is_empty()) {
                    Some(expected) => file_sha1_hex(&target).as_deref() != Some(expected),
                    None => false,
                }
            } else {
                true
            };
            if needs {
                record_launch_line(
                    instance_id,
                    &format!("Downloading Minecraft library classifier {rel}"),
                    log_file,
                    tail,
                );
                download_to_file_verified(&url, &target, sha1.as_deref()).await?;
                downloaded += 1;
            }
        }
    }
    Ok(downloaded)
}

async fn ensure_horizon_client_jar(
    state: &theseus::State,
    client_dir: &Path,
    version: &str,
    manifest: &serde_json::Value,
    instance_id: &str,
    log_file: &LaunchLogFile,
    tail: &LaunchLogTail,
) -> Result<PathBuf> {
    let version_dir = state.directories.version_dir(version);
    tokio::fs::create_dir_all(&version_dir).await?;
    let version_jar = version_dir.join(format!("{version}.jar"));
    let local = client_dir
        .join(".local")
        .join(format!("client-{version}.jar"));

    let url = manifest
        .pointer("/downloads/client/url")
        .and_then(|v| v.as_str())
        .ok_or_else(|| {
            anyhow::anyhow!("version manifest has no client jar url")
        })?;
    let expected_sha1 = manifest
        .pointer("/downloads/client/sha1")
        .and_then(|v| v.as_str());

    if version_jar.is_file() {
        if let Some(expected) = expected_sha1.filter(|s| !s.trim().is_empty()) {
            if file_sha1_hex(&version_jar).as_deref() == Some(expected) {
                return Ok(version_jar);
            }
            let _ = tokio::fs::remove_file(&version_jar).await;
        } else {
            return Ok(version_jar);
        }
    }

    if local.is_file() {
        if let Some(expected) = expected_sha1.filter(|s| !s.trim().is_empty()) {
            if file_sha1_hex(&local).as_deref() == Some(expected) {
                // Keep a copy in the shared versions cache for reuse.
                let _ = tokio::fs::copy(&local, &version_jar).await;
                return Ok(local);
            }
            let _ = tokio::fs::remove_file(&local).await;
        } else {
            return Ok(local);
        }
    }

    record_launch_line(
        instance_id,
        &format!("Downloading Minecraft {version} client jar (Mojang)"),
        log_file,
        tail,
    );
    download_to_file_verified(url, &local, expected_sha1).await?;
    // Also place into the shared version cache path when possible.
    let _ = tokio::fs::copy(&local, &version_jar).await;
    Ok(local)
}

async fn ensure_horizon_vanilla_mc_layout(
    state: &theseus::State,
    client_dir: &Path,
    version: &str,
    manifest_path: &Path,
    manifest: &serde_json::Value,
    client_jar: &Path,
    instance_id: &str,
    log_file: &LaunchLogFile,
    tail: &LaunchLogTail,
) -> Result<(PathBuf, Option<PathBuf>)> {
    let minecraft_dir = client_dir.join(".vanilla-mc");
    let versions_dir = minecraft_dir.join("versions").join(version);
    tokio::fs::create_dir_all(&versions_dir).await?;

    let target_json = versions_dir.join(format!("{version}.json"));
    let target_jar = versions_dir.join(format!("{version}.jar"));
    tokio::fs::copy(manifest_path, &target_json).await?;
    tokio::fs::copy(client_jar, &target_jar).await?;

    // horizon-prepare expects an official-launcher-like layout and does NOT download files.
    // Create real directories (no symlink/junction) to avoid Windows permission/link errors.
    let local_assets = minecraft_dir.join("assets");
    let indexes_dir = local_assets.join("indexes");
    let objects_dir = local_assets.join("objects");
    let libraries_dir = minecraft_dir.join("libraries");
    tokio::fs::create_dir_all(&indexes_dir).await?;
    tokio::fs::create_dir_all(&objects_dir).await?;
    tokio::fs::create_dir_all(&libraries_dir).await?;

    let index_id = manifest
        .pointer("/assetIndex/id")
        .and_then(|v| v.as_str())
        .unwrap_or("legacy");
    let index_path = indexes_dir.join(format!("{index_id}.json"));
    if !index_path.is_file() {
        if let Some(url) = manifest.pointer("/assetIndex/url").and_then(|v| v.as_str()) {
            record_launch_line(
                instance_id,
                &format!("Downloading Minecraft asset index {index_id} for horizon-prepare"),
                log_file,
                tail,
            );
            let expected_sha1 = manifest.pointer("/assetIndex/sha1").and_then(|v| v.as_str());
            let _ = download_to_file_verified(url, &index_path, expected_sha1).await;
        }
    }

    let downloaded_libs = ensure_horizon_libraries(
        manifest,
        &libraries_dir,
        instance_id,
        log_file,
        tail,
    )
    .await?;
    record_launch_line(
        instance_id,
        &format!("Minecraft libraries ready in .vanilla-mc/libraries ({downloaded_libs} downloaded)"),
        log_file,
        tail,
    );

    let _ = state; // keep local .vanilla-mc self-contained for horizon-prepare.
    let server_jar = ensure_horizon_server_jar(
        client_dir,
        version,
        manifest,
        instance_id,
        log_file,
        tail,
    )
    .await?;

    Ok((minecraft_dir, server_jar))
}

async fn ensure_horizon_server_jar(
    client_dir: &Path,
    version: &str,
    manifest: &serde_json::Value,
    instance_id: &str,
    log_file: &LaunchLogFile,
    tail: &LaunchLogTail,
) -> Result<Option<PathBuf>> {
    let local = client_dir
        .join(".vanilla-mc")
        .join(format!("server-{version}.jar"));
    let Some(url) = manifest
        .pointer("/downloads/server/url")
        .and_then(|v| v.as_str())
    else {
        return Ok(None);
    };
    let expected_sha1 = manifest
        .pointer("/downloads/server/sha1")
        .and_then(|v| v.as_str());
    if local.is_file() {
        if let Some(expected) = expected_sha1.filter(|s| !s.trim().is_empty()) {
            if file_sha1_hex(&local).as_deref() == Some(expected) {
                return Ok(Some(local));
            }
            let _ = tokio::fs::remove_file(&local).await;
        } else {
            return Ok(Some(local));
        }
    }
    record_launch_line(
        instance_id,
        &format!("Downloading Minecraft {version} server jar (Mojang)"),
        log_file,
        tail,
    );
    download_to_file_verified(url, &local, expected_sha1).await?;
    Ok(Some(local))
}

fn link_directory(target: &Path, link: &Path) -> Result<()> {
    if path_present(link) {
        if link_points_to(link, target) {
            return Ok(());
        }
        remove_path_for_junction(link)?;
    }
    if let Some(parent) = link.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::create_dir_all(target)?;
    #[cfg(windows)]
    {
        // Directory junction works without admin rights on Windows.
        let status = std::process::Command::new("cmd")
            .arg("/C")
            .arg("mklink")
            .arg("/J")
            .arg(link)
            .arg(target)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()?;
        if status.success() {
            return Ok(());
        }
        // Fallback: avoid hard failure on link creation; ensure link path exists as directory.
        if !path_present(link) {
            std::fs::create_dir_all(link)?;
        }
        return Ok(());
    }
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(target, link)?;
        Ok(())
    }
}

fn copy_dir_contents_recursive(src: &Path, dst: &Path) -> Result<()> {
    std::fs::create_dir_all(dst)?;
    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        let path = entry.path();
        let target = dst.join(entry.file_name());
        if path.is_dir() {
            copy_dir_contents_recursive(&path, &target)?;
        } else if path.is_file() && !target.is_file() {
            std::fs::copy(&path, &target)?;
        }
    }
    Ok(())
}

fn force_copy_prepared_resources(
    resources_root: &Path,
    alias: &str,
    target: &Path,
) -> Result<PathBuf> {
    let link = resources_root.join(alias);
    if link == target {
        return Ok(link);
    }
    if path_present(&link) {
        remove_path_for_junction(&link)?;
    }
    if let Some(parent) = link.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::create_dir_all(target)?;
    copy_dir_contents_recursive(target, &link)?;
    Ok(link)
}

fn ensure_fallback_26_3_horizon_resources(
    client_dir: &Path,
    version: &str,
) -> Result<Option<PathBuf>> {
    let resources_root = horizon_resources_root(client_dir);
    if !resources_root.is_dir() {
        return Ok(None);
    }
    let mut folders: Vec<PathBuf> = std::fs::read_dir(&resources_root)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir() && dir_is_fully_prepared(p))
        .collect();
    folders.sort_by_key(|p| {
        let name = p
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_string();
        let priority = if name == version {
            0
        } else if name == FALLBACK_HORIZON_MINECRAFT_VERSION {
            1
        } else {
            2
        };
        (priority, name)
    });
    let Some(prepared) = folders.into_iter().next() else {
        return Ok(None);
    };

    let selected = force_copy_prepared_resources(&resources_root, version, &prepared)?;
    let fallback_26_3 = force_copy_prepared_resources(
        &resources_root,
        FALLBACK_HORIZON_MINECRAFT_VERSION,
        &prepared,
    )?;

    Ok(Some(if dir_is_fully_prepared(&fallback_26_3) {
        fallback_26_3
    } else {
        selected
    }))
}

fn horizon_client_supports_resources(executable: &Path) -> bool {
    let mut command = std::process::Command::new(executable);
    command.arg("--help").stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let Ok(output) = command.output() else {
        return true;
    };
    let mut help = String::from_utf8_lossy(&output.stdout).to_string();
    help.push_str(&String::from_utf8_lossy(&output.stderr));
    help.trim().is_empty() || help.to_ascii_lowercase().contains("--resources")
}

fn force_horizon_resource_aliases(client_dir: &Path, version: &str) -> Result<PathBuf> {
    let resources_root = horizon_resources_root(client_dir);
    std::fs::create_dir_all(&resources_root)?;

    let mut folders: Vec<PathBuf> = std::fs::read_dir(&resources_root)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir() && dir_has_any_file(p))
        .collect();
    folders.sort_by_key(|p| {
        let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("").to_string();
        let priority = if name == version { 0 } else if name == FALLBACK_HORIZON_MINECRAFT_VERSION { 1 } else { 2 };
        (priority, name)
    });
    let prepared = folders.into_iter().next().ok_or_else(|| {
        anyhow::anyhow!(
            "horizon-prepare completed but no prepared resource folder found in {}",
            resources_root.display()
        )
    })?;

    let selected = force_copy_prepared_resources(&resources_root, version, &prepared)?;
    let fallback = force_copy_prepared_resources(
        &resources_root,
        FALLBACK_HORIZON_MINECRAFT_VERSION,
        &prepared,
    )?;
    Ok(if fallback.is_dir() && dir_is_fully_prepared(&fallback) { fallback } else { selected })
}

fn find_horizon_java_home(
    java_versions_dir: &Path,
    min_major: u32,
) -> Option<PathBuf> {
    let mut best: Option<(u32, PathBuf)> = None;
    for entry in std::fs::read_dir(java_versions_dir).ok()?.flatten() {
        let dir = entry.path();
        if !dir.is_dir() {
            continue;
        }
        let Ok(release) = std::fs::read_to_string(dir.join("release")) else {
            continue;
        };
        let Some(version) = release
            .lines()
            .find_map(|line| line.strip_prefix("JAVA_VERSION="))
        else {
            continue;
        };
        let version = version.trim().trim_matches('"');
        let Some(major) = version
            .split('.')
            .next()
            .and_then(|part| part.parse::<u32>().ok())
        else {
            continue;
        };
        if major < min_major {
            continue;
        }
        let better = match &best {
            None => true,
            Some((current, _)) => major > *current,
        };
        if better {
            best = Some((major, dir));
        }
    }
    best.map(|(_, dir)| dir)
}

async fn horizon_prepare_inputs(
    state: &theseus::State,
    client_dir: &Path,
    lock: &serde_json::Value,
    version: &str,
    instance_id: &str,
    log_file: &LaunchLogFile,
    tail: &LaunchLogTail,
) -> Result<Vec<(String, String)>> {
    let pin = lock_version_pin(lock, version).ok_or_else(|| {
        anyhow::anyhow!(
            "Horizon client at {} supports Minecraft {}, not {version}",
            client_dir.display(),
            lock_version(lock).unwrap_or_else(|| "unknown".to_string())
        )
    })?;
    let Some((version, manifest_path, manifest)) = choose_version_manifest(
        client_dir,
        pin,
        version,
        &state.directories.libraries_dir(),
        instance_id,
        log_file,
        tail,
    )
    .await?
    else {
        return Err(anyhow::anyhow!(
            "no usable Minecraft version manifest found"
        )
        .into());
    };

    let client_jar = ensure_horizon_client_jar(
        state,
        client_dir,
        &version,
        &manifest,
        instance_id,
        log_file,
        tail,
    )
    .await?;

    let (minecraft_dir, server_jar) = ensure_horizon_vanilla_mc_layout(
        state,
        client_dir,
        &version,
        &manifest_path,
        &manifest,
        &client_jar,
        instance_id,
        log_file,
        tail,
    )
    .await?;

    let mut inputs = vec![(
        "--minecraft-dir".to_string(),
        minecraft_dir.to_string_lossy().into_owned(),
    )];

    if let Some(server_jar) = server_jar {
        inputs.push((
            "--server-jar".to_string(),
            server_jar.to_string_lossy().into_owned(),
        ));
    }

    let java_major =
        pin.get("java_major").and_then(|v| v.as_u64()).unwrap_or(25) as u32;
    if let Some(java_home) = find_horizon_java_home(
        &state.directories.java_versions_dir(),
        java_major,
    ) {
        inputs.push((
            "--java-home".to_string(),
            java_home.to_string_lossy().into_owned(),
        ));
    }

    Ok(inputs)
}

async fn ensure_horizon_resources(
    state: &theseus::State,
    client_dir: &Path,
    version: &str,
    instance_id: &str,
    log_file: &LaunchLogFile,
    tail: &LaunchLogTail,
) -> Result<Option<PathBuf>> {
    let mut resources = marked_resources_dir(client_dir, version)
        .or_else(|| prepared_resources_dir(client_dir, version))
        .or_else(|| {
            prepared_resources_dir(client_dir, FALLBACK_HORIZON_MINECRAFT_VERSION)
        });

    if resources.is_none() {
        let _guard = HORIZON_CACHE_LOCK.lock().await;
        resources = marked_resources_dir(client_dir, version)
            .or_else(|| prepared_resources_dir(client_dir, version))
            .or_else(|| {
                prepared_resources_dir(
                    client_dir,
                    FALLBACK_HORIZON_MINECRAFT_VERSION,
                )
            });
    }

    if let Some(res) = &resources {
        let canonical = ensure_horizon_resource_aliases(client_dir, version, res)?;
        write_prepared_marker(client_dir, version, &canonical);
        let expected = horizon_resources_dir(client_dir, FALLBACK_HORIZON_MINECRAFT_VERSION);
        record_launch_line(
            instance_id,
            &format!(
                "Fast-path launch: using fully prepared Horizon resources {} (alias ensured at {})",
                canonical.display(),
                expected.display()
            ),
            log_file,
            tail,
        );
        return Ok(Some(canonical));
    }

    let marker = prepared_marker(client_dir, version);
    if marker.is_file() {
        let _ = tokio::fs::remove_file(&marker).await;
    }

    // Ensure local Horizon parity test sources exist before horizon-prepare.exe runs.
    let _ = ensure_horizon_parity_test_sources(client_dir, instance_id, log_file, tail).await;

    // Copy Horizon 26.3 prepare runtime (exporter/tooling files) into selected version dir.
    // This prevents 26.3's prepare binary from trying to compile missing local exporter sources
    // when running with --root/cwd in the selected version directory.
    if version != FALLBACK_HORIZON_MINECRAFT_VERSION {
        if let Some(src_263) = client_dir
            .parent()
            .map(|p| p.join(FALLBACK_HORIZON_MINECRAFT_VERSION))
            .filter(|p| p.is_dir())
        {
            fn should_skip(name: &str) -> bool {
                matches!(name, "horizon-client.exe" | "research-lock.json")
            }
            fn copy_dir_recursive(src: &Path, dst: &Path) -> Result<()> {
                std::fs::create_dir_all(dst)?;
                for entry in std::fs::read_dir(src)? {
                    let entry = entry?;
                    let path = entry.path();
                    let name = entry.file_name();
                    let name = name.to_string_lossy();
                    if should_skip(&name) {
                        continue;
                    }
                    let target = dst.join(name.as_ref());
                    let ft = entry.file_type()?;
                    if ft.is_dir() {
                        copy_dir_recursive(&path, &target)?;
                    } else if ft.is_file() {
                        if target.exists() {
                            continue;
                        }
                        if let Some(parent) = target.parent() {
                            std::fs::create_dir_all(parent)?;
                        }
                        std::fs::copy(&path, &target)?;
                    }
                }
                Ok(())
            }

            let src = src_263.clone();
            let dst = client_dir.to_path_buf();
            match tokio::task::spawn_blocking(move || copy_dir_recursive(&src, &dst)).await {
                Ok(Ok(())) => record_launch_line(
                    instance_id,
                    &format!(
                        "Synced Horizon 26.3 prepare runtime into {} (kept selected client exe/lock)",
                        client_dir.display()
                    ),
                    log_file,
                    tail,
                ),
                Ok(Err(err)) => record_launch_line(
                    instance_id,
                    &format!(
                        "Warning: failed to copy 26.3 prepare runtime into selected version dir: {err:?}"
                    ),
                    log_file,
                    tail,
                ),
                Err(err) => record_launch_line(
                    instance_id,
                    &format!("Warning: failed to copy 26.3 prepare runtime task: {err:?}"),
                    log_file,
                    tail,
                ),
            }
            // Pre-create parity test dir seen in os error 3 to avoid missing-path failures.
            let _ = tokio::fs::create_dir_all(
                client_dir.join("mods/horizon/src/test/java/dev/horizonlab/parity"),
            )
            .await;
        }
    }

    let Some(prepare) = find_prepare_executable_for_version(
        state,
        client_dir,
        version,
        instance_id,
        log_file,
        tail,
    )
    .await?
    else {
        return Err(anyhow::anyhow!(
            "horizon-prepare executable not found in {} or fallback Horizon client dirs (cannot prepare Minecraft {version})",
            client_dir.display()
        )
        .into());
    };

    record_launch_line(
        instance_id,
        &format!(
            "Preparing Minecraft {version} Horizon resources with {}",
            prepare.display()
        ),
        log_file,
        tail,
    );

    // Ensure research-lock.json exists and is pinned to the selected Minecraft version.
    let _lock = if let Some(lock) = ensure_research_lock_for_version(
        state,
        client_dir,
        version,
        instance_id,
        log_file,
        tail,
    )
    .await?
    {
        lock
    } else if let Some(lock) = horizon_lock(client_dir) {
        lock
    } else {
        return Err(anyhow::anyhow!(
            "Missing research-lock.json for Horizon client in {} (and failed to generate one from 26.3 template + Mojang manifest); cannot auto-download/prepare Minecraft {version}",
            client_dir.display()
        )
        .into());
    };

    let java_major = horizon_lock(client_dir)
        .as_ref()
        .and_then(|l| lock_version_pin(l, version))
        .and_then(|p| p.get("java_major"))
        .and_then(|v| v.as_u64())
        .unwrap_or(25) as u32;
    let resolved_java_home = find_horizon_java_home(&state.directories.java_versions_dir(), java_major)
        .or_else(|| find_horizon_java_home(&state.directories.java_versions_dir(), 25))
        .or_else(|| find_horizon_java_home(&state.directories.java_versions_dir(), 21))
        .or_else(|| find_horizon_java_home(&state.directories.java_versions_dir(), 17));

    // horizon-prepare does not download. Build an official-launcher-like .vanilla-mc layout first.
    let prepare_inputs = match horizon_prepare_inputs(
        state,
        client_dir,
        &_lock,
        version,
        instance_id,
        log_file,
        tail,
    )
    .await
    {
        Ok(v) => v,
        Err(error) => {
            return Err(anyhow::anyhow!(
                "Failed to prepare Mojang files for Minecraft {version} before horizon-prepare: {error:?}"
            )
            .into());
        }
    };

    let mut command = tokio::process::Command::new(&prepare);
    command.arg("--prepare").arg("--root").arg(client_dir).current_dir(client_dir);
    for (flag, value) in &prepare_inputs {
        if matches!(flag.as_str(), "--minecraft-dir" | "--server-jar") {
            command.arg(flag).arg(value);
        }
    }
    #[cfg(windows)]
    command.creation_flags(CREATE_NO_WINDOW);

    if let Some(java_home) = &resolved_java_home {
        let java_bin = java_home.join("bin");
        let sep = if cfg!(windows) { ";" } else { ":" };
        let old_path = std::env::var("PATH").unwrap_or_default();
        let new_path = if old_path.is_empty() {
            java_bin.to_string_lossy().into_owned()
        } else {
            format!("{}{}{}", java_bin.display(), sep, old_path)
        };
        command.env("JAVA_HOME", java_home);
        command.env("PATH", new_path);
        record_launch_line(
            instance_id,
            &format!("Using Java for horizon-prepare: {}", java_home.display()),
            log_file,
            tail,
        );
    } else {
        record_launch_line(
            instance_id,
            "No managed Java home found for horizon-prepare; relying on system PATH/java",
            log_file,
            tail,
        );
    }
    record_launch_line(
        instance_id,
        "horizon-prepare args: --prepare --minecraft-dir <root>/.vanilla-mc --server-jar <server-jar> --root <root>",
        log_file,
        tail,
    );

    let output = command.output().await?;
    for line in String::from_utf8_lossy(&output.stdout).lines() {
        record_launch_line(instance_id, line, log_file, tail);
    }
    for line in String::from_utf8_lossy(&output.stderr).lines() {
        record_launch_line(instance_id, line, log_file, tail);
    }
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
        let detail = if !stderr.is_empty() {
            stderr
        } else if !stdout.is_empty() {
            stdout
        } else {
            format!("exit status {}", output.status)
        };
        return Err(anyhow::anyhow!(
            "horizon-prepare failed for Minecraft {version}: {detail}"
        )
        .into());
    }
    // Immediately after prepare succeeds, force both selected-version and 26.3 aliases to
    // the actual prepared resources folder (junction on Windows, copy fallback otherwise).
    let resources = match force_horizon_resource_aliases(client_dir, version) {
        Ok(path) => Some(path),
        Err(err) => {
            record_launch_line(
                instance_id,
                &format!("Warning: failed to force Horizon resource aliases: {err:?}"),
                log_file,
                tail,
            );
            prepared_resources_dir(client_dir, version)
                .or_else(|| prepared_resources_dir(client_dir, FALLBACK_HORIZON_MINECRAFT_VERSION))
                .or_else(|| has_any_prepared_resources(client_dir).then(|| {
                    std::fs::read_dir(horizon_resources_root(client_dir))
                        .ok()
                        .and_then(|entries| {
                            entries.flatten().map(|e| e.path()).find(|p| p.is_dir() && dir_has_any_file(p))
                        })
                        .unwrap_or_else(|| horizon_resources_dir(client_dir, version))
                }))
        }
    };

    if let Some(res) = &resources {
        let canonical = ensure_horizon_resource_aliases(client_dir, version, res)?;
        if !dir_has_any_file(&canonical) {
            let detail = String::from_utf8_lossy(&output.stderr).trim().to_string();
            return Err(anyhow::anyhow!(
                "horizon-prepare completed for Minecraft {version}, but prepared resources are empty in {}{}",
                canonical.display(),
                if detail.is_empty() { String::new() } else { format!("; stderr: {detail}") }
            )
            .into());
        }
        write_prepared_marker(client_dir, version, &canonical);
        record_launch_line(
            instance_id,
            &format!(
                "Prepared Horizon resources ready at {} (selected+26.3 aliases ensured)",
                canonical.display()
            ),
            log_file,
            tail,
        );
        return Ok(Some(canonical));
    }

    Err(anyhow::anyhow!(
        "horizon-prepare finished for Minecraft {version}, but no prepared resources were found in {}",
        horizon_resources_root(client_dir).display()
    )
    .into())
}

#[tauri::command]
pub async fn minecraft_rust_launch_instance(
    instance_id: String,
    nickname: String,
    server_address: Option<String>,
) -> Result<u32> {
    let (metadata, instance_dir) = instance_context(&instance_id).await?;
    let settings =
        metadata
            .launch_overrides
            .rust_client
            .clone()
            .ok_or_else(|| {
                anyhow::anyhow!("instance is not a Minecraft Rust instance")
            })?;
    let state = theseus::State::get().await?;
    let version = resolve_instance_version(&metadata);
    let (client_dir, executable) =
        ensure_instance_client(&state, &instance_dir, &version).await?;

    let logs_dir = state.directories.instance_logs_dir(&metadata.instance.path);
    tokio::fs::create_dir_all(&logs_dir).await?;
    let log_path = logs_dir.join("launcher_log.txt");
    let mut log_file = std::fs::OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .open(&log_path)?;
    let header = format!(
        "# Minecraft Rust launcher log started at {}\n# Instance: {}\n# Minecraft: {version}\n\n\n",
        chrono::Local::now().format("%Y-%m-%d %H:%M:%S"),
        metadata.instance.path
    );
    log_file.write_all(header.as_bytes())?;
    let log_file = Arc::new(Mutex::new(log_file));
    let tail = Arc::new(Mutex::new(VecDeque::new()));
    theseus::logs::clear_live_log_buffer(&instance_id);
    let selected = metadata.applied_content_set.game_version.trim();
    if !selected.is_empty() && selected != version {
        record_launch_line(
            &instance_id,
            &format!(
                "Minecraft {selected} is not supported by the installed Horizon client; using Minecraft {version}"
            ),
            &log_file,
            &tail,
        );
    }
    record_launch_line(
        &instance_id,
        &format!(
            "Launching Minecraft {version} Rust client: {}",
            executable.display()
        ),
        &log_file,
        &tail,
    );

    let resources = ensure_horizon_resources(
        &state,
        &client_dir,
        &version,
        &instance_id,
        &log_file,
        &tail,
    )
    .await?;

    // Ensure .local/horizon-client/26.3 always exists as a junction/alias pointing to the prepared resources.
    let _ = ensure_fallback_26_3_horizon_resources(&client_dir, &version);

    let mut command = std::process::Command::new(&executable);
    command.current_dir(&client_dir);
    if let Some(resources) = resources {
        let resources = ensure_horizon_resource_aliases(&client_dir, &version, &resources)
            .unwrap_or(resources);
        // Some Horizon builds resolve .local/horizon-client/<ver> relative to game/profile cwd.
        // Mirror aliases into instance dir too so both layouts work.
        let _ = ensure_horizon_resource_aliases_in_roots(
            &[client_dir.clone(), instance_dir.clone()],
            &version,
            &resources,
        );
        let expected_26_3 =
            horizon_resources_dir(&client_dir, FALLBACK_HORIZON_MINECRAFT_VERSION);
        let resources_for_client = if expected_26_3.is_dir() && dir_has_any_file(&expected_26_3) {
            expected_26_3
        } else {
            resources.clone()
        };
        record_launch_line(
            &instance_id,
            &format!(
                "Using Horizon resources path for client: {} (client cwd: {}, profile dir: {})",
                resources_for_client.display(),
                client_dir.display(),
                instance_dir.display()
            ),
            &log_file,
            &tail,
        );
        if horizon_client_supports_resources(&executable) {
            command.arg("--resources").arg(resources_for_client);
        } else {
            record_launch_line(
                &instance_id,
                "Horizon client does not support --resources; relying on cwd and .local/horizon-client/26.3 junction",
                &log_file,
                &tail,
            );
        }
    }
    record_launch_line(
        &instance_id,
        &format!(
            "Horizon client uses its built-in Minecraft {version} pin (no version flag in --help)"
        ),
        &log_file,
        &tail,
    );
    let account_name = {
        let default_user = theseus::minecraft_auth::get_default_user()
            .await
            .ok()
            .flatten();
        let users = theseus::minecraft_auth::users().await.unwrap_or_default();
        users
            .iter()
            .find(|user| {
                default_user.is_some_and(|id| user.offline_profile.id == id)
            })
            .or_else(|| users.first())
            .map(|user| user.offline_profile.name.clone())
    };
    let player_name = account_name
        .filter(|name| !name.trim().is_empty())
        .unwrap_or(nickname);
    if let Some(name) = sanitize_horizon_player_name(&player_name) {
        command.arg("--name").arg(name);
    }
    command
        .arg("--render-distance")
        .arg(settings.render_distance.clamp(2, 64).to_string());
    let server = server_address.or(settings.server_address);
    if let Some(server) = server.filter(|server| !server.trim().is_empty()) {
        command.arg("--server").arg(server);
    }
    if metadata.launch_overrides.force_fullscreen == Some(true) {
        record_launch_line(
            &instance_id,
            "Horizon client --help does not include --fullscreen; ignoring fullscreen override",
            &log_file,
            &tail,
        );
    }
    if let Some(window) = metadata.launch_overrides.game_resolution {
        command
            .arg("--width")
            .arg(window.0.to_string())
            .arg("--height")
            .arg(window.1.to_string());
    }
    match settings.graphics_api {
        theseus::data::RustGraphicsApi::Auto => {
            command.env_remove("WGPU_BACKEND");
        }
        theseus::data::RustGraphicsApi::Vulkan => {
            command.env("WGPU_BACKEND", "vulkan");
        }
        theseus::data::RustGraphicsApi::Dx12 => {
            command.env("WGPU_BACKEND", "dx12");
        }
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());

    let mut child = command.spawn()?;
    if let Some(stdout) = child.stdout.take() {
        spawn_launch_log_reader(
            stdout,
            instance_id.clone(),
            log_file.clone(),
            tail.clone(),
        );
    }
    if let Some(stderr) = child.stderr.take() {
        spawn_launch_log_reader(
            stderr,
            instance_id.clone(),
            log_file.clone(),
            tail.clone(),
        );
    }

    let pid = child.id();
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut early_exit = None;
    while Instant::now() < deadline {
        if let Ok(Some(status)) = child.try_wait() {
            early_exit = Some(status);
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    if let Some(status) = early_exit {
        std::thread::sleep(Duration::from_millis(300));
        if !status.success() {
            let last_line = tail
                .lock()
                .ok()
                .and_then(|tail| {
                    tail.iter()
                        .rev()
                        .find(|line| !line.trim().is_empty())
                        .cloned()
                })
                .unwrap_or_else(|| "no output".to_string());
            return Err(anyhow::anyhow!(
                "Minecraft Rust client exited with {status}: {last_line}"
            )
            .into());
        }
    }

    record_launch_line(
        &instance_id,
        &format!("Minecraft Rust client started (pid {pid})"),
        &log_file,
        &tail,
    );
    Ok(pid)
}
