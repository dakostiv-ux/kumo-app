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
                stack.push(path);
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
        if prepared_resources_dir(&shared).is_none()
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
    let executable = ensure_instance_client(&state, &instance_dir).await?;
    spawn_horizon_resources_prepare(instance_id);
    Ok(executable)
}

fn spawn_horizon_resources_prepare(instance_id: String) {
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
            "\n# Horizon resources prepare started at {}\n\n",
            chrono::Local::now().format("%Y-%m-%d %H:%M:%S")
        );
        let _ = log_file.write_all(header.as_bytes());
        let log_file = Arc::new(Mutex::new(log_file));
        let tail = Arc::new(Mutex::new(VecDeque::new()));
        let Ok(executable) =
            ensure_instance_client(&state, &instance_dir).await
        else {
            return;
        };
        let Some(client_dir) = executable.parent().map(Path::to_path_buf)
        else {
            return;
        };
        let _ = ensure_horizon_resources(
            &state,
            &client_dir,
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

fn dir_has_any_entry(dir: &Path) -> bool {
    std::fs::read_dir(dir).is_ok_and(|mut entries| entries.next().is_some())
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

fn prepared_resources_dir(client_dir: &Path) -> Option<PathBuf> {
    let base = client_dir.join(".local").join("horizon-client");
    let mut dirs = std::fs::read_dir(base)
        .ok()?
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_dir() && dir_has_any_file(path))
        .collect::<Vec<_>>();
    dirs.sort();
    dirs.into_iter().next()
}

fn prepared_marker(client_dir: &Path) -> PathBuf {
    client_dir.join(".local").join(".prepared")
}

fn write_prepared_marker(client_dir: &Path, resources: &Path) {
    let marker = prepared_marker(client_dir);
    if let Some(parent) = marker.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(marker, format!("{}\n", resources.display()));
}

fn marked_resources_dir(client_dir: &Path) -> Option<PathBuf> {
    let marker = prepared_marker(client_dir);
    let resources = PathBuf::from(std::fs::read_to_string(marker).ok()?.trim());
    (resources.is_dir() && dir_has_any_entry(&resources)).then_some(resources)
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
    lock: &serde_json::Value,
    libraries_dir: &Path,
    instance_id: &str,
    log_file: &LaunchLogFile,
    tail: &LaunchLogTail,
) -> Result<Option<(String, PathBuf, serde_json::Value)>> {
    let version = lock_string(lock, "/minecraft/version").unwrap_or("");
    if version.is_empty() {
        return Ok(None);
    }
    let mut shas = Vec::new();
    if let Some(sha) = lock_string(lock, "/minecraft/manifest_sha1") {
        shas.push(sha.to_string());
    }
    if let Some(accepted) = lock
        .pointer("/minecraft/accepted_manifest_sha1")
        .and_then(|v| v.as_array())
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
    instance_id: &str,
    log_file: &LaunchLogFile,
    tail: &LaunchLogTail,
) -> Result<Vec<(String, String)>> {
    let Some((version, manifest_path, manifest)) = choose_version_manifest(
        client_dir,
        lock,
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

    let java_major = lock
        .pointer("/minecraft/java_major")
        .and_then(|v| v.as_u64())
        .unwrap_or(25) as u32;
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
    instance_id: &str,
    log_file: &LaunchLogFile,
    tail: &LaunchLogTail,
) -> Result<Option<PathBuf>> {
    if let Some(resources) = marked_resources_dir(client_dir) {
        return Ok(Some(resources));
    }
    if let Some(resources) = prepared_resources_dir(client_dir) {
        write_prepared_marker(client_dir, &resources);
        return Ok(Some(resources));
    }
    let _guard = HORIZON_CACHE_LOCK.lock().await;
    if let Some(resources) = marked_resources_dir(client_dir) {
        return Ok(Some(resources));
    }
    if let Some(resources) = prepared_resources_dir(client_dir) {
        write_prepared_marker(client_dir, &resources);
        return Ok(Some(resources));
    }
    let marker = prepared_marker(client_dir);
    if marker.is_file() {
        let _ = tokio::fs::remove_file(&marker).await;
    }
    let Some(prepare) = find_prepare_executable(client_dir) else {
        return Ok(None);
    };

    record_launch_line(
        instance_id,
        &format!("Preparing Horizon resources with {}", prepare.display()),
        log_file,
        tail,
    );

    let mut command = tokio::process::Command::new(&prepare);
    command
        .arg("--prepare")
        .arg("--progress")
        .arg("json")
        .arg("--root")
        .arg(client_dir)
        .current_dir(client_dir);
    #[cfg(windows)]
    command.creation_flags(CREATE_NO_WINDOW);
    if let Some(lock) = horizon_lock(client_dir) {
        match horizon_prepare_inputs(
            state,
            client_dir,
            &lock,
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
    let resources = prepared_resources_dir(client_dir);
    if let Some(resources) = &resources {
        write_prepared_marker(client_dir, resources);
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
    let executable = ensure_instance_client(&state, &instance_dir).await?;
    let client_dir = executable
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| instance_dir.clone());

    let logs_dir = state.directories.instance_logs_dir(&metadata.instance.path);
    tokio::fs::create_dir_all(&logs_dir).await?;
    let log_path = logs_dir.join("launcher_log.txt");
    let mut log_file = std::fs::OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .open(&log_path)?;
    let header = format!(
        "# Minecraft Rust launcher log started at {}\n# Instance: {}\n\n\n",
        chrono::Local::now().format("%Y-%m-%d %H:%M:%S"),
        metadata.instance.path
    );
    log_file.write_all(header.as_bytes())?;
    let log_file = Arc::new(Mutex::new(log_file));
    let tail = Arc::new(Mutex::new(VecDeque::new()));
    theseus::logs::clear_live_log_buffer(&instance_id);
    record_launch_line(
        &instance_id,
        &format!("Launching Minecraft Rust client: {}", executable.display()),
        &log_file,
        &tail,
    );

    let resources = ensure_horizon_resources(
        &state,
        &client_dir,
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
