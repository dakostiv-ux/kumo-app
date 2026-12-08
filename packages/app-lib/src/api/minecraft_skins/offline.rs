//! Local skins and capes for offline-mode accounts.
//!
//! Files are kept in `<app dir>/offline-wardrobe/<username>/` and are applied to
//! instances on launch in the layout expected by the CustomSkinLoader mod.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use anyhow::{Context, bail};
use serde::{Deserialize, Serialize};
use tokio::fs;
use tracing::{info, warn};

use super::{
    Bytes, MinecraftSkinVariant, UrlOrBlob, normalize_skin_texture, png_util,
};
use crate::state::{CachedEntry, ModLoader};
use crate::util::fetch;
use crate::{ErrorKind, State};

const LEGACY_SKIN_FILE: &str = "skin.png";
const LEGACY_CAPE_FILE: &str = "cape.png";
const META_FILE: &str = "meta.json";
const SKINS_DIR: &str = "skins";
const CAPES_DIR: &str = "capes";
const LEGACY_ENTRY_ID: &str = "legacy";
const CUSTOM_SKIN_LOADER_PROJECT_ID: &str = "customskinloader";

/// CustomSkinLoader configuration used for offline accounts.
///
/// `LocalSkin` is the only profile source so an offline player always gets the
/// skin and cape selected in the launcher, never a same-named online profile.
const CUSTOM_SKIN_LOADER_CONFIG: &str = r#"{
  "version": "15.0.1",
  "buildNumber": 15,
  "loadlist": [
    {
      "name": "LocalSkin",
      "type": "Legacy",
      "checkPNG": false,
      "model": "auto",
      "skin": "LocalSkin/skins/{USERNAME}.png",
      "cape": "LocalSkin/capes/{USERNAME}.png",
      "elytra": "LocalSkin/elytras/{USERNAME}.png",
      "cacheExpiry": 0
    }
  ],
  "enableDynamicSkull": true,
  "enableTransparentSkin": true,
  "forceLoadAllTextures": true,
  "forceIgnoreHttpsCertificate": false,
  "enableCape": true,
  "threadPoolSize": 3,
  "enableLocalProfileCache": false,
  "enableCacheAutoClean": false,
  "forceCache": false,
  "cacheExpiry": 0
}
"#;

/// A saved skin of an offline-mode player.
#[derive(Debug, Clone, Serialize)]
pub struct OfflineWardrobeSkin {
    pub id: String,
    /// The skin texture as a PNG data URL.
    pub texture: String,
}

/// A saved cape of an offline-mode player.
#[derive(Debug, Clone, Serialize)]
pub struct OfflineWardrobeCape {
    pub id: String,
    /// The cape texture as a PNG data URL.
    pub texture: String,
}

/// The local wardrobe of an offline-mode player.
#[derive(Debug, Clone, Serialize)]
pub struct OfflineWardrobe {
    pub skins: Vec<OfflineWardrobeSkin>,
    pub capes: Vec<OfflineWardrobeCape>,
    pub equipped_skin: Option<String>,
    pub equipped_cape: Option<String>,
    /// The arm model used by the equipped skin.
    pub variant: MinecraftSkinVariant,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct WardrobeMeta {
    #[serde(default)]
    equipped_skin: Option<String>,
    #[serde(default)]
    equipped_cape: Option<String>,
    #[serde(default)]
    variant: Option<MinecraftSkinVariant>,
}

fn sanitized_username(username: &str) -> crate::Result<String> {
    let safe: String = username
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))
        .collect();

    if safe.is_empty() {
        bail!(ErrorKind::InputError(
            "invalid offline username".to_string()
        ));
    }

    Ok(safe)
}

/// Validates entry ids that come from the frontend and are used as file names.
fn sanitized_key(key: &str) -> crate::Result<String> {
    let is_safe = !key.is_empty()
        && key
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'));
    if !is_safe {
        bail!(ErrorKind::InputError(
            "invalid wardrobe entry id".to_string()
        ));
    }

    Ok(key.to_string())
}

fn wardrobe_dir(app_dir: &Path, username: &str) -> crate::Result<PathBuf> {
    Ok(app_dir
        .join("offline-wardrobe")
        .join(sanitized_username(username)?))
}

fn effective_variant(variant: MinecraftSkinVariant) -> MinecraftSkinVariant {
    match variant {
        MinecraftSkinVariant::Slim => MinecraftSkinVariant::Slim,
        _ => MinecraftSkinVariant::Classic,
    }
}

async fn read_meta(dir: &Path) -> WardrobeMeta {
    match fs::read(dir.join(META_FILE)).await {
        Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or_default(),
        Err(_) => WardrobeMeta::default(),
    }
}

async fn write_meta(dir: &Path, meta: &WardrobeMeta) -> crate::Result<()> {
    fs::create_dir_all(dir).await?;
    let raw = serde_json::to_vec_pretty(meta)?;
    fs::write(dir.join(META_FILE), raw).await?;
    Ok(())
}

async fn read_data_url(path: &Path) -> crate::Result<Option<String>> {
    match fs::read(path).await {
        Ok(bytes) => {
            Ok(png_util::blob_to_data_url(&bytes).map(|url| url.to_string()))
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.into()),
    }
}

type WardrobeEntry = (String, PathBuf, Option<SystemTime>);

async fn list_entries(dir: &Path) -> Vec<WardrobeEntry> {
    let mut entries = Vec::new();
    let Ok(mut read_dir) = fs::read_dir(dir).await else {
        return entries;
    };

    loop {
        match read_dir.next_entry().await {
            Ok(Some(entry)) => {
                let path = entry.path();
                if path.extension().and_then(|ext| ext.to_str()) != Some("png")
                {
                    continue;
                }
                let Ok(file_type) = entry.file_type().await else {
                    continue;
                };
                if !file_type.is_file() {
                    continue;
                }
                let Some(id) = path.file_stem().and_then(|stem| stem.to_str())
                else {
                    continue;
                };
                let modified = entry
                    .metadata()
                    .await
                    .ok()
                    .and_then(|metadata| metadata.modified().ok());
                entries.push((id.to_string(), path, modified));
            }
            Ok(None) => break,
            Err(_) => break,
        }
    }

    entries.sort_by(|a, b| a.2.cmp(&b.2));
    entries
}

/// Moves the single skin/cape files of older launcher versions into the
/// multi-entry layout. Returns whether a legacy file was imported.
async fn migrate_legacy_file(
    dir: &Path,
    legacy_file: &str,
    target_dir: &str,
) -> crate::Result<bool> {
    let source = dir.join(legacy_file);
    if !tokio::fs::try_exists(&source).await.unwrap_or(false) {
        return Ok(false);
    }

    let target_dir = dir.join(target_dir);
    fs::create_dir_all(&target_dir).await?;
    let target = target_dir.join(format!("{LEGACY_ENTRY_ID}.png"));

    if tokio::fs::try_exists(&target).await.unwrap_or(false) {
        // The legacy file was already imported before
        let _ = fs::remove_file(&source).await;
        return Ok(false);
    }

    fs::rename(&source, &target).await?;
    Ok(true)
}

async fn sync_legacy_files(dir: &Path) -> crate::Result<WardrobeMeta> {
    let mut meta = read_meta(dir).await;

    let migrated_skin =
        migrate_legacy_file(dir, LEGACY_SKIN_FILE, SKINS_DIR).await?;
    let migrated_cape =
        migrate_legacy_file(dir, LEGACY_CAPE_FILE, CAPES_DIR).await?;

    if migrated_skin || migrated_cape {
        if migrated_skin && meta.equipped_skin.is_none() {
            meta.equipped_skin = Some(LEGACY_ENTRY_ID.to_string());
        }
        if migrated_cape && meta.equipped_cape.is_none() {
            meta.equipped_cape = Some(LEGACY_ENTRY_ID.to_string());
        }
        write_meta(dir, &meta).await?;
    }

    Ok(meta)
}

async fn load_wardrobe(
    app_dir: &Path,
    username: &str,
) -> crate::Result<OfflineWardrobe> {
    let dir = wardrobe_dir(app_dir, username)?;
    let meta = sync_legacy_files(&dir).await?;

    let skin_entries = list_entries(&dir.join(SKINS_DIR)).await;
    let cape_entries = list_entries(&dir.join(CAPES_DIR)).await;

    let equipped_skin = meta
        .equipped_skin
        .clone()
        .filter(|id| skin_entries.iter().any(|(entry, _, _)| entry == id));
    let equipped_cape = meta
        .equipped_cape
        .clone()
        .filter(|id| cape_entries.iter().any(|(entry, _, _)| entry == id));

    let mut skins = Vec::new();
    for (id, path, _) in skin_entries {
        if let Some(texture) = read_data_url(&path).await? {
            skins.push(OfflineWardrobeSkin { id, texture });
        }
    }

    let mut capes = Vec::new();
    for (id, path, _) in cape_entries {
        if let Some(texture) = read_data_url(&path).await? {
            capes.push(OfflineWardrobeCape { id, texture });
        }
    }

    Ok(OfflineWardrobe {
        skins,
        capes,
        equipped_skin,
        equipped_cape,
        variant: meta
            .variant
            .map(effective_variant)
            .unwrap_or(MinecraftSkinVariant::Classic),
    })
}

async fn load_current(
    app_dir: &Path,
    username: &str,
) -> crate::Result<OfflineWardrobe> {
    load_wardrobe(app_dir, username).await
}

/// Reads the local wardrobe for the given offline username.
#[tracing::instrument]
pub async fn get_offline_wardrobe(
    username: String,
) -> crate::Result<OfflineWardrobe> {
    let state = State::get().await?;
    load_current(&state.directories.settings_dir, &username).await
}

/// Saves and normalizes a new local skin, equipping it.
#[tracing::instrument(skip(texture_blob))]
pub async fn add_offline_wardrobe_skin(
    username: String,
    texture_blob: Bytes,
    variant: MinecraftSkinVariant,
) -> crate::Result<OfflineWardrobe> {
    let normalized = normalize_skin_texture(&UrlOrBlob::Blob(texture_blob))
        .await
        .context(ErrorKind::InvalidSkinTexture)?;

    let state = State::get().await?;
    let dir = wardrobe_dir(&state.directories.settings_dir, &username)?;
    let id = uuid::Uuid::new_v4().simple().to_string();

    let skins_dir = dir.join(SKINS_DIR);
    fs::create_dir_all(&skins_dir).await?;
    fs::write(skins_dir.join(format!("{id}.png")), &normalized).await?;

    let mut meta = read_meta(&dir).await;
    meta.equipped_skin = Some(id);
    meta.variant = Some(effective_variant(variant));
    write_meta(&dir, &meta).await?;
    sync_wardrobe_to_instances(&state, &username).await;

    load_current(&state.directories.settings_dir, &username).await
}

/// Equips a saved local skin.
#[tracing::instrument]
pub async fn equip_offline_wardrobe_skin(
    username: String,
    id: String,
) -> crate::Result<OfflineWardrobe> {
    let key = sanitized_key(&id)?;
    let state = State::get().await?;
    let dir = wardrobe_dir(&state.directories.settings_dir, &username)?;
    let path = dir.join(SKINS_DIR).join(format!("{key}.png"));

    if !tokio::fs::try_exists(&path).await.unwrap_or(false) {
        bail!(ErrorKind::InputError("skin not found".to_string()));
    }

    let mut meta = read_meta(&dir).await;
    meta.equipped_skin = Some(key);
    write_meta(&dir, &meta).await?;
    sync_wardrobe_to_instances(&state, &username).await;

    load_current(&state.directories.settings_dir, &username).await
}

/// Deletes a saved local skin.
#[tracing::instrument]
pub async fn remove_offline_wardrobe_skin(
    username: String,
    id: String,
) -> crate::Result<OfflineWardrobe> {
    remove_entry(&username, &id, SKINS_DIR, EntryKind::Skin).await
}

/// Saves a new local cape, equipping it. Standard (64x32) and HD (multiples of
/// 64) capes are accepted.
#[tracing::instrument(skip(texture_blob))]
pub async fn add_offline_wardrobe_cape(
    username: String,
    texture_blob: Bytes,
) -> crate::Result<OfflineWardrobe> {
    let (width, height) = png_util::dimensions(&texture_blob)
        .context(ErrorKind::InvalidSkinTexture)?;

    if width < 64 || width % 64 != 0 || height != width / 2 {
        bail!(ErrorKind::InvalidSkinTexture);
    }

    let state = State::get().await?;
    let dir = wardrobe_dir(&state.directories.settings_dir, &username)?;
    let id = uuid::Uuid::new_v4().simple().to_string();

    let capes_dir = dir.join(CAPES_DIR);
    fs::create_dir_all(&capes_dir).await?;
    fs::write(capes_dir.join(format!("{id}.png")), &texture_blob).await?;

    let mut meta = read_meta(&dir).await;
    meta.equipped_cape = Some(id);
    write_meta(&dir, &meta).await?;
    sync_wardrobe_to_instances(&state, &username).await;

    load_current(&state.directories.settings_dir, &username).await
}

/// Equips a saved local cape, or removes it when `id` is `None`.
#[tracing::instrument]
pub async fn equip_offline_wardrobe_cape(
    username: String,
    id: Option<String>,
) -> crate::Result<OfflineWardrobe> {
    let state = State::get().await?;
    let dir = wardrobe_dir(&state.directories.settings_dir, &username)?;

    let mut meta = read_meta(&dir).await;
    meta.equipped_cape = match id {
        Some(id) => {
            let key = sanitized_key(&id)?;
            let path = dir.join(CAPES_DIR).join(format!("{key}.png"));
            if !tokio::fs::try_exists(&path).await.unwrap_or(false) {
                bail!(ErrorKind::InputError("cape not found".to_string()));
            }
            Some(key)
        }
        None => None,
    };
    write_meta(&dir, &meta).await?;
    sync_wardrobe_to_instances(&state, &username).await;

    load_current(&state.directories.settings_dir, &username).await
}

/// Deletes a saved local cape.
#[tracing::instrument]
pub async fn remove_offline_wardrobe_cape(
    username: String,
    id: String,
) -> crate::Result<OfflineWardrobe> {
    remove_entry(&username, &id, CAPES_DIR, EntryKind::Cape).await
}

enum EntryKind {
    Skin,
    Cape,
}

async fn remove_entry(
    username: &str,
    id: &str,
    subdir: &str,
    kind: EntryKind,
) -> crate::Result<OfflineWardrobe> {
    let key = sanitized_key(id)?;
    let state = State::get().await?;
    let dir = wardrobe_dir(&state.directories.settings_dir, username)?;

    match fs::remove_file(dir.join(subdir).join(format!("{key}.png"))).await {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(error.into()),
    }

    let mut meta = read_meta(&dir).await;
    let equipped = match kind {
        EntryKind::Skin => &mut meta.equipped_skin,
        EntryKind::Cape => &mut meta.equipped_cape,
    };

    if equipped.as_deref() == Some(key.as_str()) {
        *equipped = None;
        write_meta(&dir, &meta).await?;
    }

    sync_wardrobe_to_instances(&state, username).await;

    load_current(&state.directories.settings_dir, username).await
}

/// Updates the arm model of the local skin.
#[tracing::instrument]
pub async fn set_offline_wardrobe_variant(
    username: String,
    variant: MinecraftSkinVariant,
) -> crate::Result<OfflineWardrobe> {
    let state = State::get().await?;
    let dir = wardrobe_dir(&state.directories.settings_dir, &username)?;

    let mut meta = read_meta(&dir).await;
    meta.variant = Some(effective_variant(variant));
    write_meta(&dir, &meta).await?;
    sync_wardrobe_to_instances(&state, &username).await;

    load_current(&state.directories.settings_dir, &username).await
}

/// File names the equipped texture is copied under inside an instance:
/// the exact nickname, its lowercase form and the generic `default.png`.
fn wardrobe_file_names(name: &str) -> Vec<String> {
    let lower = name.to_ascii_lowercase();
    let mut names = vec![format!("{name}.png")];
    if lower != name {
        names.push(format!("{lower}.png"));
    }
    names.push("default.png".to_string());
    names
}

async fn sync_entry(
    source_dir: &Path,
    id: Option<&str>,
    target_dir: &Path,
    file_names: &[String],
) -> crate::Result<()> {
    let bytes = match id.and_then(|id| sanitized_key(id).ok()) {
        Some(key) => fs::read(source_dir.join(format!("{key}.png"))).await.ok(),
        None => None,
    };

    if bytes.is_some() {
        fs::create_dir_all(target_dir).await?;
    }

    for name in file_names {
        let target = target_dir.join(name);
        match &bytes {
            Some(bytes) => fs::write(&target, bytes).await?,
            None => match fs::remove_file(&target).await {
                Ok(()) => {}
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(error) => return Err(error.into()),
            },
        }
    }

    Ok(())
}

async fn custom_skin_loader_installed(instance_dir: &Path) -> bool {
    let mods_dir = instance_dir.join("mods");
    let Ok(mut entries) = fs::read_dir(&mods_dir).await else {
        return false;
    };

    loop {
        match entries.next_entry().await {
            Ok(Some(entry)) => {
                let name = entry.file_name().to_string_lossy().to_lowercase();
                if name.contains("customskinloader")
                    && (name.ends_with(".jar")
                        || name.ends_with(".jar.disabled"))
                {
                    return true;
                }
            }
            Ok(None) => return false,
            Err(_) => return false,
        }
    }
}

fn custom_skin_loader_loader_tags(
    loader: ModLoader,
) -> Option<&'static [&'static str]> {
    match loader {
        ModLoader::Vanilla => None,
        ModLoader::Fabric => Some(&["fabric"]),
        // Quilt runs Fabric mods, but prefer native Quilt releases when present.
        ModLoader::Quilt => Some(&["quilt", "fabric"]),
        ModLoader::Forge => Some(&["forge"]),
        ModLoader::NeoForge => Some(&["neoforge"]),
    }
}

fn is_mod_jar(filename: &str) -> bool {
    let name = filename.to_ascii_lowercase();
    name.ends_with(".jar")
        && !name.contains("sources")
        && !name.contains("javadoc")
}

/// Downloads CustomSkinLoader from Modrinth into the instance's `mods` folder
/// when the instance has a supported mod loader, no copy is installed yet,
/// and the offline wardrobe has an equipped skin or cape.
#[tracing::instrument]
pub async fn ensure_custom_skin_loader(
    instance_dir: &Path,
    username: &str,
    game_version: &str,
    loader: ModLoader,
) -> crate::Result<()> {
    let Some(loader_tags) = custom_skin_loader_loader_tags(loader) else {
        return Ok(());
    };

    if custom_skin_loader_installed(instance_dir).await {
        return Ok(());
    }

    let state = State::get().await?;
    let dir = wardrobe_dir(&state.directories.settings_dir, username)?;
    let meta = sync_legacy_files(&dir).await?;
    let has_customization =
        meta.equipped_skin.is_some() || meta.equipped_cape.is_some();
    if !has_customization {
        return Ok(());
    }

    let Some(versions) = CachedEntry::get_project_versions(
        CUSTOM_SKIN_LOADER_PROJECT_ID,
        None,
        &state.pool,
        &state.api_semaphore,
    )
    .await?
    else {
        return Ok(());
    };

    let candidate = versions
        .iter()
        .filter(|version| {
            version.game_versions.iter().any(|gv| gv == game_version)
                && version.loaders.iter().any(|version_loader| {
                    loader_tags
                        .iter()
                        .any(|tag| version_loader.eq_ignore_ascii_case(tag))
                })
        })
        .max_by_key(|version| {
            (version.version_type == "release", version.date_published)
        });

    let Some(version) = candidate else {
        info!(
            "No compatible CustomSkinLoader version for {game_version} ({loader:?})"
        );
        return Ok(());
    };

    let file = version
        .files
        .iter()
        .find(|file| file.primary && is_mod_jar(&file.filename))
        .or_else(|| {
            version.files.iter().find(|file| is_mod_jar(&file.filename))
        });

    let Some(file) = file else {
        return Ok(());
    };

    let sha1 = file.hashes.get("sha1").map(String::as_str);
    let bytes = fetch::fetch(
        &file.url,
        sha1,
        None,
        None,
        &state.api_semaphore,
        &state.pool,
    )
    .await?;

    let file_name = Path::new(&file.filename)
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| {
            ErrorKind::InputError("invalid mod filename".to_string())
        })?;

    let mods_dir = instance_dir.join("mods");
    fs::create_dir_all(&mods_dir).await?;
    fs::write(mods_dir.join(file_name), &bytes).await?;

    info!(
        "Installed CustomSkinLoader {} for {game_version} ({loader:?})",
        version.version_number
    );

    Ok(())
}

/// Copies the equipped local wardrobe into the CustomSkinLoader layout of an
/// instance.
///
/// The cosmetic files and the config are always rewritten so the local skin
/// keeps its priority over any online source for this offline account.
#[tracing::instrument]
pub async fn apply_offline_wardrobe_to_instance(
    instance_dir: &Path,
    username: &str,
) -> crate::Result<()> {
    let state = State::get().await?;
    let dir = wardrobe_dir(&state.directories.settings_dir, username)?;

    if !tokio::fs::try_exists(&dir).await.unwrap_or(false) {
        return Ok(());
    }

    let meta = sync_legacy_files(&dir).await?;
    let name = sanitized_username(username)?;
    let file_names = wardrobe_file_names(&name);
    let local_root = instance_dir.join("CustomSkinLoader").join("LocalSkin");

    sync_entry(
        &dir.join(SKINS_DIR),
        meta.equipped_skin.as_deref(),
        &local_root.join("skins"),
        &file_names,
    )
    .await?;
    sync_entry(
        &dir.join(CAPES_DIR),
        meta.equipped_cape.as_deref(),
        &local_root.join("capes"),
        &file_names,
    )
    .await?;

    let config_dir = instance_dir.join("CustomSkinLoader");
    fs::create_dir_all(&config_dir).await?;
    fs::write(
        config_dir.join("CustomSkinLoader.json"),
        CUSTOM_SKIN_LOADER_CONFIG,
    )
    .await?;

    Ok(())
}

/// Pushes the current wardrobe of an offline account into every instance.
async fn sync_wardrobe_to_instances(state: &State, username: &str) {
    let instances_dir = state.directories.instances_dir();
    let Ok(mut read_dir) = fs::read_dir(&instances_dir).await else {
        return;
    };

    loop {
        let Ok(entry) = read_dir.next_entry().await else {
            break;
        };
        let Some(entry) = entry else {
            break;
        };
        let Ok(file_type) = entry.file_type().await else {
            continue;
        };
        if !file_type.is_dir() {
            continue;
        }

        if let Err(error) =
            apply_offline_wardrobe_to_instance(&entry.path(), username).await
        {
            warn!(
                "Failed to apply offline wardrobe to {}: {error:?}",
                entry.path().display()
            );
        }
    }
}
