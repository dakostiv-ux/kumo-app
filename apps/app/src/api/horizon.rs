use crate::api::Result;
use serde::{Deserialize, Serialize};
use std::io::Read;
use std::path::{Component, Path, PathBuf};

const MANIFEST_NAME: &str = "horizon-modpack.toml";
const OVERRIDES_PREFIX: &str = "overrides/";
const PACKS_DIR: &str = "horizon-packs";
const PACK_ARCHIVE_NAME: &str = "pack.hpack";
const PACK_META_NAME: &str = "pack.json";
const PACK_HOME_DIR: &str = "home";

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct HorizonPackManifest {
    pub format: u32,
    pub id: String,
    pub name: String,
    pub version: String,
    pub description: String,
    pub authors: Vec<String>,
    pub game: String,
    pub mods: Vec<HorizonPackMod>,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct HorizonPackMod {
    pub id: String,
    pub version: String,
    pub sha256: Option<String>,
    pub side: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HorizonPackInfo {
    pub manifest: HorizonPackManifest,
    pub overrides: Vec<String>,
    pub file_size: u64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HorizonInstalledPack {
    pub id: String,
    pub name: String,
    pub version: String,
    pub path: PathBuf,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HorizonInstallResult {
    pub id: String,
    pub path: PathBuf,
    pub pack_json: PathBuf,
    pub home_dir: PathBuf,
    pub overrides_installed: usize,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct HorizonPackJson<'a> {
    manifest: &'a HorizonPackManifest,
    source_file: Option<String>,
    installed_at: String,
}

pub fn init<R: tauri::Runtime>() -> tauri::plugin::TauriPlugin<R> {
    tauri::plugin::Builder::new("horizon")
        .invoke_handler(tauri::generate_handler![
            horizon_pack_info,
            horizon_install_pack,
            horizon_list_packs,
            horizon_remove_pack,
        ])
        .build()
}

fn open_archive(
    pack_path: &Path,
) -> Result<zip::ZipArchive<std::io::BufReader<std::fs::File>>> {
    let file = std::fs::File::open(pack_path)?;
    let archive = zip::ZipArchive::new(std::io::BufReader::new(file)).map_err(
        |error| {
            anyhow::anyhow!(
                "{} is not a valid Horizon pack archive: {error}",
                pack_path.display()
            )
        },
    )?;
    Ok(archive)
}

fn read_manifest(
    archive: &mut zip::ZipArchive<std::io::BufReader<std::fs::File>>,
) -> Result<HorizonPackManifest> {
    let index = (0..archive.len())
        .find(|index| {
            archive
                .by_index(*index)
                .map(|entry| {
                    entry
                        .name()
                        .map(|name| name == MANIFEST_NAME)
                        .unwrap_or(false)
                })
                .unwrap_or(false)
        })
        .ok_or_else(|| {
            anyhow::anyhow!("no {MANIFEST_NAME} found - not a Horizon modpack")
        })?;

    let mut entry = archive.by_index(index)?;
    let mut contents = String::new();
    entry.read_to_string(&mut contents)?;
    let manifest: HorizonPackManifest = toml::from_str(&contents)
        .map_err(|error| anyhow::anyhow!("invalid {MANIFEST_NAME}: {error}"))?;
    if manifest.format != 1 {
        return Err(anyhow::anyhow!(
            "unsupported Horizon pack format {} (expected 1)",
            manifest.format
        )
        .into());
    }
    if manifest.id.is_empty() {
        return Err(
            anyhow::anyhow!("Horizon pack manifest is missing an id").into()
        );
    }
    Ok(manifest)
}

#[tauri::command]
pub async fn horizon_pack_info(pack_path: PathBuf) -> Result<HorizonPackInfo> {
    let file_size = tokio::fs::metadata(&pack_path).await?.len();
    let mut archive = open_archive(&pack_path)?;

    let mut overrides = Vec::new();
    for index in 0..archive.len() {
        let entry = archive.by_index(index)?;
        let name = entry
            .name()
            .map(|name| name.into_owned())
            .unwrap_or_default();
        if let Some(rest) = name.strip_prefix(OVERRIDES_PREFIX)
            && !rest.is_empty()
        {
            overrides.push(rest.to_string());
        }
    }

    let manifest = read_manifest(&mut archive)?;
    Ok(HorizonPackInfo {
        manifest,
        overrides,
        file_size,
    })
}

#[tauri::command]
pub async fn horizon_install_pack(
    profile_dir: PathBuf,
    pack_path: PathBuf,
) -> Result<HorizonInstallResult> {
    let mut archive = open_archive(&pack_path)?;
    let manifest = read_manifest(&mut archive)?;

    let packs_dir = profile_dir.join(PACKS_DIR);
    let pack_dir = packs_dir.join(&manifest.id);
    let home_dir = pack_dir.join(PACK_HOME_DIR);
    tokio::fs::create_dir_all(&home_dir).await?;

    tokio::fs::copy(&pack_path, pack_dir.join(PACK_ARCHIVE_NAME)).await?;

    let source_file = pack_path
        .file_name()
        .map(|name| name.to_string_lossy().to_string());
    let pack_json = serde_json::to_string_pretty(&HorizonPackJson {
        manifest: &manifest,
        source_file,
        installed_at: chrono::Utc::now().to_rfc3339(),
    })?;
    let pack_json_path = pack_dir.join(PACK_META_NAME);
    tokio::fs::write(&pack_json_path, pack_json).await?;

    let mut overrides_installed = 0usize;
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index)?;
        let entry_name = entry
            .name()
            .map_err(|error| anyhow::anyhow!("invalid entry name: {error}"))?
            .into_owned();
        let Some(relative) = entry_name
            .strip_prefix(OVERRIDES_PREFIX)
            .filter(|rest| !rest.is_empty())
            .map(PathBuf::from)
        else {
            continue;
        };
        if relative
            .components()
            .any(|component| !matches!(component, Component::Normal(_)))
        {
            tracing::warn!(
                "skipping unsafe override path {} in {}",
                relative.display(),
                pack_path.display()
            );
            continue;
        }

        let destination = home_dir.join(&relative);
        if entry.is_dir() {
            tokio::fs::create_dir_all(&destination).await?;
            continue;
        }
        if let Some(parent) = destination.parent() {
            tokio::fs::create_dir_all(parent).await?;
        }

        let mut buffer = Vec::with_capacity(entry.size() as usize);
        entry.read_to_end(&mut buffer)?;
        tokio::fs::write(&destination, &buffer).await?;
        overrides_installed += 1;
    }

    Ok(HorizonInstallResult {
        id: manifest.id,
        path: pack_dir,
        pack_json: pack_json_path,
        home_dir,
        overrides_installed,
    })
}

#[tauri::command]
pub async fn horizon_list_packs(
    profile_dir: PathBuf,
) -> Result<Vec<HorizonInstalledPack>> {
    let packs_dir = profile_dir.join(PACKS_DIR);
    let mut packs = Vec::new();
    let Ok(mut entries) = tokio::fs::read_dir(&packs_dir).await else {
        return Ok(packs);
    };
    while let Some(entry) = entries.next_entry().await? {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let pack_json_path = path.join(PACK_META_NAME);
        let Ok(contents) = tokio::fs::read_to_string(&pack_json_path).await
        else {
            continue;
        };
        let Ok(value) = serde_json::from_str::<serde_json::Value>(&contents)
        else {
            continue;
        };
        let manifest = value.get("manifest");
        let get_str = |key: &str| {
            manifest
                .and_then(|m| m.get(key))
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .to_string()
        };
        packs.push(HorizonInstalledPack {
            id: entry.file_name().to_string_lossy().to_string(),
            name: get_str("name"),
            version: get_str("version"),
            path,
        });
    }
    packs.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(packs)
}

#[tauri::command]
pub async fn horizon_remove_pack(
    profile_dir: PathBuf,
    pack_id: String,
) -> Result<()> {
    if pack_id.is_empty()
        || pack_id
            .chars()
            .any(|c| c == '/' || c == '\\' || c == '.' || c == '\0')
    {
        return Err(anyhow::anyhow!("invalid Horizon pack id").into());
    }
    let pack_dir = profile_dir.join(PACKS_DIR).join(&pack_id);
    if pack_dir.is_dir() {
        tokio::fs::remove_dir_all(&pack_dir).await?;
    }
    Ok(())
}
