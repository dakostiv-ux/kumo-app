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

async fn ensure_instance_client(instance_dir: &Path) -> Result<PathBuf> {
    let client_dir = instance_dir.join("rust-client");
    tokio::fs::create_dir_all(&client_dir).await?;
    if let Some(executable) = find_executable_recursive(&client_dir) {
        return Ok(executable);
    }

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
            archive.extract(&client_dir)?;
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
        if let Some(executable) = find_executable_recursive(&client_dir) {
            return Ok(executable);
        }
    }

    Err(
        anyhow::anyhow!("no compatible Minecraft Rust client release found")
            .into(),
    )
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
    ensure_instance_client(&instance_dir).await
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

fn prepared_resources_dir(client_dir: &Path) -> Option<PathBuf> {
    let base = client_dir.join(".local").join("horizon-client");
    let mut dirs = std::fs::read_dir(base)
        .ok()?
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_dir())
        .collect::<Vec<_>>();
    dirs.sort();
    dirs.into_iter().next()
}

async fn ensure_horizon_resources(
    client_dir: &Path,
    instance_id: &str,
    log_file: &LaunchLogFile,
    tail: &LaunchLogTail,
) -> Result<Option<PathBuf>> {
    if let Some(resources) = prepared_resources_dir(client_dir) {
        return Ok(Some(resources));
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
    let output = tokio::process::Command::new(&prepare)
        .arg("--prepare")
        .arg("--progress")
        .arg("json")
        .current_dir(client_dir)
        .output()
        .await?;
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
    Ok(prepared_resources_dir(client_dir))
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
    let executable = ensure_instance_client(&instance_dir).await?;
    let client_dir = executable
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| instance_dir.clone());

    let state = theseus::State::get().await?;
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

    let resources =
        ensure_horizon_resources(&client_dir, &instance_id, &log_file, &tail)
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
    if !nickname.trim().is_empty() {
        command.arg("--name").arg(nickname);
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
