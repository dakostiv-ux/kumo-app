use crate::api::Result;
use serde::Serialize;
use std::path::PathBuf;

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

fn asset_score(name: &str) -> usize {
    let name = name.to_lowercase();
    platform_keywords()
        .iter()
        .filter(|keyword| name.contains(**keyword))
        .count()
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

fn find_executable(dir: &PathBuf) -> Option<PathBuf> {
    let paths: Vec<PathBuf> = std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_file())
        .collect();

    if let Some(path) = paths.iter().find(|path| {
        path.file_name()
            .map(|name| {
                let name = name.to_string_lossy().to_lowercase();
                name.starts_with("horizon")
                    || name.starts_with("minecraft-rust")
            })
            .unwrap_or(false)
    }) {
        return Some(path.clone());
    }

    #[cfg(windows)]
    {
        paths.into_iter().find(|path| {
            path.extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("exe"))
        })
    }
    #[cfg(not(windows))]
    {
        None
    }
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
