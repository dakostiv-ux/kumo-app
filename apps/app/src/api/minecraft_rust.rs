use crate::api::Result;
use serde::Serialize;
use std::collections::VecDeque;
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const RELEASES_URL: &str =
    "https://api.github.com/repos/horizon-rust/horizon/releases?per_page=10";
const CLIENTS_DIR: &str = "clients";
const DOWNLOADS_DIR: &str = "downloads";
const FALLBACK_HORIZON_MINECRAFT_VERSION: &str = "26.3";
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x08000000;

#[derive(Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MinecraftRustAsset {
    pub name: String,
    pub url: String,
    pub size: u64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MinecraftRustRelease {
    pub tag: String,
    pub name: Option<String>,
    pub url: String,
    pub published_at: Option<String>,
    pub prerelease: bool,
    pub assets: Vec<MinecraftRustAsset>,
}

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
        .build()
        .unwrap_or_else(|_| reqwest::Client::new())
}

static HORIZON_CACHE_LOCK: tokio::sync::Mutex<()> =
    tokio::sync::Mutex::const_new(());

fn shared_client_dir(state: &theseus::State) -> PathBuf {
    state
        .directories
        .metadata_dir()
        .join("horizon-client")
        .join("client")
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
    if std::fs::remove_dir(path).is_err() {
        std::fs::remove_dir_all(path)?;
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

fn launch_api_json(
    executable: &Path,
    root: Option<&Path>,
) -> Option<serde_json::Value> {
    let mut command = std::process::Command::new(executable);
    command.arg("--launch-api");
    if let Some(root) = root {
        command.arg("--root").arg(root);
    }
    if let Some(parent) = root.or_else(|| executable.parent()) {
        command.current_dir(parent);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let output = command.output().ok()?;
    if !output.status.success() {
        return None;
    }
    serde_json::from_slice(&output.stdout).ok()
}

fn launch_api_supports_option(api: &serde_json::Value, name: &str) -> bool {
    api.get("options")
        .and_then(|options| options.as_array())
        .is_some_and(|options| {
            options.iter().any(|option| {
                option.as_str() == Some(name)
                    || option.get("name").and_then(|value| value.as_str())
                        == Some(name)
            })
        })
}

fn launch_api_version_option(api: &serde_json::Value) -> Option<String> {
    let options = api.get("options")?.as_array()?;
    for name in ["--version", "--minecraft-version", "--game-version"] {
        let supported = options.iter().any(|option| {
            option.get("name").and_then(|value| value.as_str()) == Some(name)
                && option.get("value").is_some_and(|value| !value.is_null())
        });
        if supported {
            return Some(name.to_string());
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

fn horizon_lock_files(root: &Path) -> Vec<PathBuf> {
    let mut locks = Vec::new();
    let mut queue = VecDeque::from([(root.to_path_buf(), 0usize)]);
    while let Some((dir, depth)) = queue.pop_front() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        let mut children = Vec::new();
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_file() {
                if path.file_name().is_some_and(|name| {
                    name.to_string_lossy() == "research-lock.json"
                }) {
                    locks.push(path);
                }
            } else if path.is_dir() && depth < 4 {
                let name = entry.file_name().to_string_lossy().to_string();
                if !skip_horizon_scan_dir(&name) {
                    children.push((path, depth + 1));
                }
            }
        }
        children.sort_by(|a, b| a.0.cmp(&b.0));
        queue.extend(children);
    }
    locks
}

fn horizon_lock_roots(root: &Path) -> Vec<(PathBuf, String)> {
    let mut roots = Vec::new();
    for lock_path in horizon_lock_files(root) {
        let Some(lock) = read_lock_file(&lock_path) else {
            continue;
        };
        let Some(version) = lock_version(&lock) else {
            continue;
        };
        let Some(dir) = lock_path.parent() else {
            continue;
        };
        if !roots.iter().any(|(known, _)| known == dir) {
            roots.push((dir.to_path_buf(), version));
        }
    }
    roots
}

fn prepare_executables(root: &Path) -> Vec<PathBuf> {
    let mut executables = Vec::new();
    let mut queue = VecDeque::from([(root.to_path_buf(), 0usize)]);
    while let Some((dir, depth)) = queue.pop_front() {
        if let Some(prepare) = find_prepare_executable(&dir) {
            executables.push(prepare);
        }
        if depth >= 4 {
            continue;
        }
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        let mut children = Vec::new();
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                let name = entry.file_name().to_string_lossy().to_string();
                if !skip_horizon_scan_dir(&name) {
                    children.push((path, depth + 1));
                }
            }
        }
        children.sort_by(|a, b| a.0.cmp(&b.0));
        queue.extend(children);
    }
    executables
}

fn versions_from_launch_api(
    executable: &Path,
    root: Option<&Path>,
) -> Vec<String> {
    let Some(api) = launch_api_json(executable, root) else {
        return Vec::new();
    };
    let mut versions = Vec::new();
    if let Some(version) = api.get("minecraft").and_then(|v| v.as_str()) {
        push_supported_version(&mut versions, version);
    }
    for key in ["minecraft_versions", "supported_versions", "versions"] {
        if let Some(items) = api.get(key).and_then(|v| v.as_array()) {
            for item in items {
                if let Some(version) = item
                    .as_str()
                    .or_else(|| item.get("version").and_then(|v| v.as_str()))
                    .or_else(|| item.get("id").and_then(|v| v.as_str()))
                {
                    push_supported_version(&mut versions, version);
                }
            }
        }
    }
    versions
}

fn horizon_root_for_executable(
    shared_root: &Path,
    executable: &Path,
) -> PathBuf {
    let mut current = executable.parent().map(Path::to_path_buf);
    while let Some(dir) = current {
        if dir.join("research-lock.json").is_file() {
            return dir;
        }
        if dir == shared_root {
            break;
        }
        current = dir.parent().map(Path::to_path_buf);
    }
    executable
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| shared_root.to_path_buf())
}

fn supported_versions_for_dir(dir: &Path) -> Vec<String> {
    let mut default_version = None;
    let mut versions = Vec::new();
    if let Some(executable) =
        cached_executable(dir).or_else(|| find_executable_recursive(dir))
    {
        let root = horizon_root_for_executable(dir, &executable);
        if let Some(lock) = horizon_lock(&root) {
            default_version = lock_version(&lock);
            collect_lock_versions(&lock, &mut versions);
        }
    }
    for (root, version) in horizon_lock_roots(dir) {
        if find_executable_recursive(&root).is_none() {
            continue;
        }
        if let Some(lock) = horizon_lock(&root) {
            collect_lock_versions(&lock, &mut versions);
        } else {
            push_supported_version(&mut versions, &version);
        }
    }
    if versions.is_empty() {
        for prepare in prepare_executables(dir) {
            let root = prepare.parent();
            for version in versions_from_launch_api(&prepare, root) {
                push_supported_version(&mut versions, &version);
            }
            if !versions.is_empty() {
                default_version.get_or_insert_with(|| versions[0].clone());
                break;
            }
        }
    }

    let default_version = default_version
        .filter(|version| versions.iter().any(|known| known == version))
        .or_else(|| versions.first().cloned())
        .unwrap_or_else(|| FALLBACK_HORIZON_MINECRAFT_VERSION.to_string());
    let mut ordered = Vec::new();
    push_supported_version(&mut ordered, &default_version);
    let mut remaining = versions
        .into_iter()
        .filter(|version| version != &default_version)
        .collect::<Vec<_>>();
    remaining.sort_by(|a, b| b.cmp(a));
    for version in remaining {
        push_supported_version(&mut ordered, &version);
    }
    ordered
}

fn resolve_instance_version(
    metadata: &theseus::data::InstanceMetadata,
    shared_root: &Path,
) -> String {
    let supported = supported_versions_for_dir(shared_root);
    let selected = metadata.applied_content_set.game_version.trim();
    if is_safe_version_component(selected)
        && supported.iter().any(|version| version == selected)
    {
        return selected.to_string();
    }
    supported
        .first()
        .cloned()
        .unwrap_or_else(|| FALLBACK_HORIZON_MINECRAFT_VERSION.to_string())
}

fn client_root_and_executable_for_version(
    shared_root: &Path,
    fallback_executable: &Path,
    version: &str,
) -> (PathBuf, PathBuf) {
    let fallback_root =
        horizon_root_for_executable(shared_root, fallback_executable);
    if let Some(lock) = horizon_lock(&fallback_root)
        && lock_version(&lock).as_deref() == Some(version)
    {
        return (fallback_root, fallback_executable.to_path_buf());
    }
    for (root, lock_version) in horizon_lock_roots(shared_root) {
        if lock_version != version {
            continue;
        }
        if let Some(executable) = find_executable_recursive(&root) {
            return (root, executable);
        }
    }
    (fallback_root, fallback_executable.to_path_buf())
}

#[tauri::command]
pub async fn minecraft_rust_supported_versions() -> Result<Vec<String>> {
    let state = theseus::State::get().await?;
    Ok(supported_versions_for_dir(&shared_client_dir(&state)))
}

#[tauri::command]
pub async fn minecraft_rust_get_releases() -> Result<Vec<MinecraftRustRelease>>
{
    let response = http_client().get(RELEASES_URL).send().await?;
    if !response.status().is_success() {
        return Err(anyhow::anyhow!(
            "failed to fetch Minecraft Rust releases: {}",
            response.status()
        )
        .into());
    }
    let releases: Vec<serde_json::Value> = response.json().await?;
    Ok(releases
        .into_iter()
        .map(|release| MinecraftRustRelease {
            tag: release
                .get("tag_name")
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .to_string(),
            name: release
                .get("name")
                .and_then(|v| v.as_str())
                .map(ToString::to_string),
            url: release
                .get("html_url")
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .to_string(),
            published_at: release
                .get("published_at")
                .and_then(|v| v.as_str())
                .map(ToString::to_string),
            prerelease: release
                .get("prerelease")
                .and_then(|v| v.as_bool())
                .unwrap_or(false),
            assets: release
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
                .unwrap_or_default(),
        })
        .filter(|release| !release.tag.is_empty())
        .collect())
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

async fn download_client_release(client_dir: &Path) -> Result<Option<PathBuf>> {
    let releases = minecraft_rust_get_releases().await?;
    for release in releases {
        let mut assets = release.assets;
        assets.sort_by_key(|asset| std::cmp::Reverse(asset_score(&asset.name)));
        let Some(asset) = assets
            .into_iter()
            .find(|asset| asset_score(&asset.name) > 0)
        else {
            continue;
        };
        let response = http_client().get(&asset.url).send().await?;
        if !response.status().is_success() {
            continue;
        }
        let bytes = response.bytes().await?;
        let archive_path = client_dir.join(&asset.name);
        tokio::fs::write(&archive_path, &bytes).await?;

        let name = asset.name.to_lowercase();
        if name.ends_with(".zip") {
            let file = std::fs::File::open(&archive_path)?;
            let mut archive = zip::ZipArchive::new(file)?;
            archive.extract(client_dir)?;
        } else if cfg!(windows) && name.ends_with(".exe") {
            tokio::fs::copy(
                &archive_path,
                client_dir.join("minecraft-rust.exe"),
            )
            .await?;
        } else if !name.ends_with(".dmg") && !name.ends_with(".pkg") {
            tokio::fs::copy(&archive_path, client_dir.join(&asset.name))
                .await?;
        } else {
            continue;
        }
        let _ = tokio::fs::remove_file(&archive_path).await;
        if let Some(executable) = find_executable_recursive(client_dir) {
            return Ok(Some(executable));
        }
    }
    Ok(None)
}

async fn ensure_instance_client(
    state: &theseus::State,
    instance_dir: &Path,
) -> Result<PathBuf> {
    let shared = shared_client_dir(state);
    let legacy = instance_dir.join("rust-client");

    if let Some(executable) = cached_executable(&shared)
        && link_points_to(&legacy, &shared)
    {
        return Ok(executable);
    }

    let _guard = HORIZON_CACHE_LOCK.lock().await;
    if let Some(executable) = cached_executable(&shared)
        && link_points_to(&legacy, &shared)
    {
        return Ok(executable);
    }

    let mut executable = cached_executable(&shared)
        .or_else(|| find_executable_recursive(&shared));

    if executable.is_none()
        && legacy.is_dir()
        && !path_is_link(&legacy)
        && find_executable_recursive(&legacy).is_some()
    {
        if shared.exists() {
            move_dir_contents(&legacy, &shared).await?;
            let _ = tokio::fs::remove_dir_all(&legacy).await;
        } else if tokio::fs::rename(&legacy, &shared).await.is_err() {
            move_dir_contents(&legacy, &shared).await?;
            let _ = tokio::fs::remove_dir_all(&legacy).await;
        }
        executable = find_executable_recursive(&shared);
    }

    if executable.is_none() {
        tokio::fs::create_dir_all(&shared).await?;
        executable = download_client_release(&shared).await?;
        if executable.is_none() {
            return Err(anyhow::anyhow!(
                "no compatible Minecraft Rust client release found"
            )
            .into());
        }
    }

    if !path_is_link(&legacy) {
        let legacy_local = legacy.join(".local");
        let shared_local = shared.join(".local");
        if path_present(&legacy_local) && !path_present(&shared_local) {
            let _ = tokio::fs::rename(&legacy_local, &shared_local).await;
        }
        let legacy_resources = legacy_local.join("horizon-client");
        let shared_resources = shared_local.join("horizon-client");
        if !has_any_prepared_resources(&shared)
            && path_present(&legacy_resources)
        {
            if let Some(parent) = shared_resources.parent() {
                let _ = tokio::fs::create_dir_all(parent).await;
            }
            let _ =
                tokio::fs::rename(&legacy_resources, &shared_resources).await;
        }
    }

    if !link_points_to(&legacy, &shared) {
        remove_path_for_junction(&legacy)?;
        link_directory(&shared, &legacy)?;
    }

    let executable = executable.ok_or_else(|| {
        anyhow::anyhow!("no compatible Minecraft Rust client release found")
    })?;
    write_executable_marker(&shared, &executable);
    Ok(executable)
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
    let primary_executable =
        ensure_instance_client(&state, &instance_dir).await?;
    let shared_root = shared_client_dir(&state);
    let version = resolve_instance_version(&metadata, &shared_root);
    let (_, executable) = client_root_and_executable_for_version(
        &shared_root,
        &primary_executable,
        &version,
    );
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
        let Ok(primary_executable) =
            ensure_instance_client(&state, &instance_dir).await
        else {
            return;
        };
        let shared_root = shared_client_dir(&state);
        let (client_dir, _) = client_root_and_executable_for_version(
            &shared_root,
            &primary_executable,
            &version,
        );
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

fn find_prepare_executable(dir: &Path) -> Option<PathBuf> {
    std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_file())
        .find(|path| {
            let name = path
                .file_name()
                .map(|name| name.to_string_lossy().to_lowercase())
                .unwrap_or_default();
            name.starts_with("horizon-prepare")
                && if cfg!(windows) {
                    name.ends_with(".exe")
                } else {
                    !name.contains('.')
                }
        })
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

fn prepared_resources_dir(client_dir: &Path, version: &str) -> Option<PathBuf> {
    let resources = horizon_resources_dir(client_dir, version);
    (resources.is_dir() && dir_has_any_file(&resources)).then_some(resources)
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

async fn download_to_file(url: &str, target: &Path) -> Result<()> {
    if let Some(parent) = target.parent() {
        tokio::fs::create_dir_all(parent).await?;
    }
    let response = http_client().get(url).send().await?;
    if !response.status().is_success() {
        return Err(anyhow::anyhow!(
            "download failed for {url}: {}",
            response.status()
        )
        .into());
    }
    let bytes = response.bytes().await?;
    tokio::fs::write(target, &bytes).await?;
    Ok(())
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
        let Some((rel, url)) = library_artifact(lib) else {
            continue;
        };
        let target = libraries_dir.join(rel);
        if target.is_file() {
            continue;
        }
        record_launch_line(
            instance_id,
            &format!("Downloading Minecraft library {rel}"),
            log_file,
            tail,
        );
        download_to_file(url, &target).await?;
        downloaded += 1;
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
    let version_jar = state
        .directories
        .version_dir(version)
        .join(format!("{version}.jar"));
    if version_jar.is_file() {
        return Ok(version_jar);
    }
    let local = client_dir
        .join(".local")
        .join(format!("client-{version}.jar"));
    if local.is_file() {
        return Ok(local);
    }
    let url = manifest
        .pointer("/downloads/client/url")
        .and_then(|v| v.as_str())
        .ok_or_else(|| {
            anyhow::anyhow!("version manifest has no client jar url")
        })?;
    record_launch_line(
        instance_id,
        &format!("Downloading Minecraft {version} client jar"),
        log_file,
        tail,
    );
    download_to_file(url, &local).await?;
    Ok(local)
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
        .join(".local")
        .join(format!("server-{version}.jar"));
    if local.is_file() {
        return Ok(Some(local));
    }
    let Some(url) = manifest
        .pointer("/downloads/server/url")
        .and_then(|v| v.as_str())
    else {
        return Ok(None);
    };
    record_launch_line(
        instance_id,
        &format!("Downloading Minecraft {version} server jar"),
        log_file,
        tail,
    );
    download_to_file(url, &local).await?;
    Ok(Some(local))
}

fn link_directory(target: &Path, link: &Path) -> Result<()> {
    if let Some(parent) = link.parent() {
        std::fs::create_dir_all(parent)?;
    }
    #[cfg(windows)]
    {
        let link = link.display().to_string().replace('\'', "''");
        let target = target.display().to_string().replace('\'', "''");
        let status = std::process::Command::new("powershell")
            .arg("-NoProfile")
            .arg("-Command")
            .arg(format!(
                "New-Item -ItemType Junction -Path '{link}' -Target '{target}' | Out-Null"
            ))
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()?;
        if !status.success() {
            return Err(anyhow::anyhow!(
                "failed to create assets directory link"
            )
            .into());
        }
    }
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(target, link)?;
    }
    Ok(())
}

async fn ensure_horizon_assets(
    state: &theseus::State,
    client_dir: &Path,
    manifest: &serde_json::Value,
    instance_id: &str,
    log_file: &LaunchLogFile,
    tail: &LaunchLogTail,
) -> Result<PathBuf> {
    let assets_root = client_dir.join(".local").join("horizon-assets");
    let indexes_dir = assets_root.join("indexes");
    tokio::fs::create_dir_all(&indexes_dir).await?;
    let objects_target = state.directories.objects_dir();
    tokio::fs::create_dir_all(&objects_target).await?;
    let objects_link = assets_root.join("objects");
    if !objects_link.exists() {
        link_directory(&objects_target, &objects_link)?;
    }

    let index_id = manifest
        .pointer("/assetIndex/id")
        .and_then(|v| v.as_str())
        .unwrap_or("34")
        .to_string();
    let index_path = indexes_dir.join(format!("{index_id}.json"));
    if !index_path.is_file() {
        if let Some(url) =
            manifest.pointer("/assetIndex/url").and_then(|v| v.as_str())
        {
            record_launch_line(
                instance_id,
                "Downloading Minecraft asset index",
                log_file,
                tail,
            );
            download_to_file(url, &index_path).await?;
        }
    }

    let index_text = tokio::fs::read_to_string(&index_path)
        .await
        .unwrap_or_default();
    let index: serde_json::Value =
        serde_json::from_str(&index_text).unwrap_or(serde_json::Value::Null);
    let mut total = 0usize;
    let mut missing = 0usize;
    if let Some(objects) = index.get("objects").and_then(|v| v.as_object()) {
        missing = objects
            .values()
            .filter_map(|object| object.get("hash").and_then(|v| v.as_str()))
            .filter(|hash| hash.len() >= 2)
            .filter(|hash| !objects_link.join(&hash[..2]).join(hash).is_file())
            .count();
        total = objects.len();
    }
    if missing > 0 {
        record_launch_line(
            instance_id,
            &format!(
                "Downloading {missing} missing Minecraft asset objects ({total} total)"
            ),
            log_file,
            tail,
        );
        let mut downloaded = 0usize;
        if let Some(objects) = index.get("objects").and_then(|v| v.as_object())
        {
            for object in objects.values() {
                let Some(hash) = object.get("hash").and_then(|v| v.as_str())
                else {
                    continue;
                };
                if hash.len() < 2 {
                    continue;
                }
                let target = objects_link.join(&hash[..2]).join(hash);
                if target.is_file() {
                    continue;
                }
                let url = format!(
                    "https://resources.download.minecraft.net/{}/{hash}",
                    &hash[..2]
                );
                if download_to_file(&url, &target).await.is_ok() {
                    downloaded += 1;
                    if downloaded % 100 == 0 {
                        record_launch_line(
                            instance_id,
                            &format!(
                                "Downloaded {downloaded}/{missing} asset objects"
                            ),
                            log_file,
                            tail,
                        );
                    }
                }
            }
        }
        record_launch_line(
            instance_id,
            &format!("Downloaded {downloaded}/{missing} asset objects"),
            log_file,
            tail,
        );
    }
    Ok(assets_root)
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

    let mut inputs = vec![
        (
            "--version-json".to_string(),
            manifest_path.to_string_lossy().into_owned(),
        ),
        (
            "--client-jar".to_string(),
            ensure_horizon_client_jar(
                state,
                client_dir,
                &version,
                &manifest,
                instance_id,
                log_file,
                tail,
            )
            .await?
            .to_string_lossy()
            .into_owned(),
        ),
    ];

    let libraries_dir = state.directories.libraries_dir();
    let downloaded = ensure_horizon_libraries(
        &manifest,
        &libraries_dir,
        instance_id,
        log_file,
        tail,
    )
    .await?;
    record_launch_line(
        instance_id,
        &format!("Minecraft libraries ready ({downloaded} downloaded)"),
        log_file,
        tail,
    );
    inputs.push((
        "--libraries-dir".to_string(),
        libraries_dir.to_string_lossy().into_owned(),
    ));

    let assets_dir = ensure_horizon_assets(
        state,
        client_dir,
        &manifest,
        instance_id,
        log_file,
        tail,
    )
    .await?;
    inputs.push((
        "--assets-dir".to_string(),
        assets_dir.to_string_lossy().into_owned(),
    ));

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

    if let Some(server_jar) = ensure_horizon_server_jar(
        client_dir,
        &version,
        &manifest,
        instance_id,
        log_file,
        tail,
    )
    .await?
    {
        inputs.push((
            "--server-jar".to_string(),
            server_jar.to_string_lossy().into_owned(),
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
    if let Some(resources) = marked_resources_dir(client_dir, version) {
        return Ok(Some(resources));
    }
    if let Some(resources) = prepared_resources_dir(client_dir, version) {
        write_prepared_marker(client_dir, version, &resources);
        return Ok(Some(resources));
    }
    let _guard = HORIZON_CACHE_LOCK.lock().await;
    if let Some(resources) = marked_resources_dir(client_dir, version) {
        return Ok(Some(resources));
    }
    if let Some(resources) = prepared_resources_dir(client_dir, version) {
        write_prepared_marker(client_dir, version, &resources);
        return Ok(Some(resources));
    }
    let marker = prepared_marker(client_dir, version);
    if marker.is_file() {
        let _ = tokio::fs::remove_file(&marker).await;
    }
    let Some(prepare) = find_prepare_executable(client_dir) else {
        return Ok(None);
    };

    let resources_dir = horizon_resources_dir(client_dir, version);
    let prepare_api = launch_api_json(&prepare, Some(client_dir));
    let prepare_supports_output = prepare_api
        .as_ref()
        .is_some_and(|api| launch_api_supports_option(api, "--output"));
    let prepare_version_option =
        prepare_api.as_ref().and_then(launch_api_version_option);

    record_launch_line(
        instance_id,
        &format!(
            "Preparing Minecraft {version} Horizon resources with {}",
            prepare.display()
        ),
        log_file,
        tail,
    );
    if let Some(option) = &prepare_version_option {
        record_launch_line(
            instance_id,
            &format!("Passing {option} {version} to horizon-prepare"),
            log_file,
            tail,
        );
    } else {
        record_launch_line(
            instance_id,
            &format!(
                "horizon-prepare uses the Minecraft {version} pin in {} (no version argument supported)",
                client_dir.join("research-lock.json").display()
            ),
            log_file,
            tail,
        );
    }

    let mut command = tokio::process::Command::new(&prepare);
    command
        .arg("--prepare")
        .arg("--progress")
        .arg("json")
        .arg("--root")
        .arg(client_dir)
        .current_dir(client_dir);
    if prepare_supports_output {
        command.arg("--output").arg(&resources_dir);
    }
    if let Some(option) = &prepare_version_option {
        command.arg(option).arg(version);
    }
    #[cfg(windows)]
    command.creation_flags(CREATE_NO_WINDOW);
    if let Some(lock) = horizon_lock(client_dir) {
        match horizon_prepare_inputs(
            state,
            client_dir,
            &lock,
            version,
            instance_id,
            log_file,
            tail,
        )
        .await
        {
            Ok(inputs) => {
                for (flag, value) in inputs {
                    command.arg(flag).arg(value);
                }
            }
            Err(error) => {
                record_launch_line(
                    instance_id,
                    &format!(
                        "Could not gather Minecraft files for prepare: {error:?}"
                    ),
                    log_file,
                    tail,
                );
            }
        }
    }
    let output = command.output().await?;
    for line in String::from_utf8_lossy(&output.stdout).lines() {
        record_launch_line(instance_id, line, log_file, tail);
    }
    for line in String::from_utf8_lossy(&output.stderr).lines() {
        record_launch_line(instance_id, line, log_file, tail);
    }
    if !output.status.success() {
        return Err(anyhow::anyhow!(
            "horizon-prepare failed with {}",
            output.status
        )
        .into());
    }
    let resources = prepared_resources_dir(client_dir, version);
    if let Some(resources) = &resources {
        write_prepared_marker(client_dir, version, resources);
    }
    Ok(resources)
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
    let primary_executable =
        ensure_instance_client(&state, &instance_dir).await?;
    let shared_root = shared_client_dir(&state);
    let version = resolve_instance_version(&metadata, &shared_root);
    let (client_dir, executable) = client_root_and_executable_for_version(
        &shared_root,
        &primary_executable,
        &version,
    );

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

    let mut command = std::process::Command::new(&executable);
    command
        .current_dir(&client_dir)
        .arg("--game-dir")
        .arg(&instance_dir)
        .arg("--player-dir")
        .arg(&instance_dir);
    if let Some(resources) = resources {
        command.arg("--resources").arg(resources);
    }
    let client_api = launch_api_json(&executable, None);
    if let Some(option) =
        client_api.as_ref().and_then(launch_api_version_option)
    {
        record_launch_line(
            &instance_id,
            &format!("Passing {option} {version} to Horizon client"),
            &log_file,
            &tail,
        );
        command.arg(option).arg(&version);
    } else {
        record_launch_line(
            &instance_id,
            &format!(
                "Horizon client uses its built-in Minecraft {version} pin (no version argument supported)"
            ),
            &log_file,
            &tail,
        );
    }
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
        .arg(settings.render_distance.clamp(2, 128).to_string());
    let server = server_address.or(settings.server_address);
    if let Some(server) = server.filter(|server| !server.trim().is_empty()) {
        command.arg("--server").arg(server);
    }
    if metadata.launch_overrides.force_fullscreen == Some(true) {
        command.arg("--fullscreen");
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
