//! Per-account settings snapshots.
//!
//! Every account (offline username, Microsoft profile, or the local fallback)
//! gets one entry in `<settings dir>/account-settings.json`, mirrored into the
//! `app_metadata` table so a lost or corrupt file can always be rebuilt from
//! the database. The frontend owns the payload format; this module only keeps
//! the entries safe and moves them in and out of export files.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use anyhow::bail;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::fs;

use crate::{ErrorKind, State};

pub const FILE_NAME: &str = "account-settings.json";
const FILE_VERSION: u32 = 1;
const EXPORT_VERSION: u32 = 1;
const DB_KEY_PREFIX: &str = "kumo_account_profile:";
const ACCENT_KEY: &str = "kumo_accent_color";
const MAX_IMPORT_BYTES: u64 = 32 * 1024 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AccountSettingsFile {
    #[serde(default = "default_file_version")]
    pub version: u32,
    #[serde(default)]
    pub accounts: HashMap<String, Value>,
}

fn default_file_version() -> u32 {
    FILE_VERSION
}

impl Default for AccountSettingsFile {
    fn default() -> Self {
        Self {
            version: FILE_VERSION,
            accounts: HashMap::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImportedAccountProfile {
    pub account_key: String,
    pub profile: Value,
}

#[derive(Serialize, Deserialize)]
struct ExportedAccountProfile {
    kumo_account_settings: u32,
    account_key: String,
    exported_at: String,
    profile: Value,
}

fn validated_key(account_key: &str) -> crate::Result<String> {
    let key = account_key.trim();
    let is_valid = !key.is_empty()
        && key.len() <= 128
        && key
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'));

    if !is_valid {
        bail!(ErrorKind::InputError(
            "invalid account key".to_string()
        ));
    }

    Ok(key.to_string())
}

fn is_hex_color(value: &str) -> bool {
    let Some(hex) = value.strip_prefix('#') else {
        return false;
    };

    matches!(hex.len(), 3 | 6) && hex.chars().all(|c| c.is_ascii_hexdigit())
}

pub async fn path() -> crate::Result<PathBuf> {
    Ok(State::get()
        .await?
        .directories
        .settings_dir
        .join(FILE_NAME))
}

async fn read_file(path: &Path) -> AccountSettingsFile {
    match fs::read(path).await {
        Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or_else(|error| {
            tracing::warn!("Failed to parse {FILE_NAME}: {error}");
            AccountSettingsFile::default()
        }),
        Err(_) => AccountSettingsFile::default(),
    }
}

async fn write_file(path: &Path, file: &AccountSettingsFile) -> crate::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).await?;
    }

    let raw = serde_json::to_vec_pretty(file)?;
    let temp = path.with_file_name(format!("{FILE_NAME}.tmp"));
    fs::write(&temp, raw).await?;

    if let Err(error) = fs::rename(&temp, path).await {
        let _ = fs::remove_file(&temp).await;
        return Err(error.into());
    }

    Ok(())
}

async fn read_db_entry(key: &str) -> crate::Result<Option<Value>> {
    let state = State::get().await?;
    let raw = sqlx::query_scalar::<_, String>(
        "SELECT value FROM app_metadata WHERE key = ?",
    )
    .bind(format!("{DB_KEY_PREFIX}{key}"))
    .fetch_optional(&state.pool)
    .await?;

    Ok(raw.and_then(|raw| serde_json::from_str(&raw).ok()))
}

async fn write_db_entry(key: &str, profile: &Value) -> crate::Result<()> {
    let state = State::get().await?;
    sqlx::query(
        "INSERT INTO app_metadata (key, value, updated_at) VALUES (?, ?, unixepoch()) \
         ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at",
    )
    .bind(format!("{DB_KEY_PREFIX}{key}"))
    .bind(serde_json::to_string(profile)?)
    .execute(&state.pool)
    .await?;

    Ok(())
}

async fn write_accent_mirror(profile: &Value) -> crate::Result<()> {
    let Some(color) = profile
        .get("appearance")
        .and_then(|appearance| appearance.get("accent_color"))
        .and_then(Value::as_str)
    else {
        return Ok(());
    };

    if !is_hex_color(color) {
        return Ok(());
    }

    let state = State::get().await?;
    sqlx::query(
        "INSERT INTO app_metadata (key, value, updated_at) VALUES (?, ?, unixepoch()) \
         ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at",
    )
    .bind(ACCENT_KEY)
    .bind(color.to_ascii_lowercase())
    .execute(&state.pool)
    .await?;

    Ok(())
}

pub async fn get(account_key: String) -> crate::Result<Option<Value>> {
    let key = validated_key(&account_key)?;
    let file = read_file(&path().await?).await;

    if let Some(profile) = file.accounts.get(&key) {
        return Ok(Some(profile.clone()));
    }

    read_db_entry(&key).await
}

pub async fn save(account_key: String, profile: Value) -> crate::Result<()> {
    let key = validated_key(&account_key)?;

    if !profile.is_object() {
        bail!(ErrorKind::InputError(
            "account profile must be a JSON object".to_string()
        ));
    }

    let file_path = path().await?;
    let mut file = read_file(&file_path).await;
    file.version = FILE_VERSION;
    file.accounts.insert(key.clone(), profile.clone());
    write_file(&file_path, &file).await?;

    write_db_entry(&key, &profile).await?;
    write_accent_mirror(&profile).await?;

    Ok(())
}

pub async fn remove(account_key: String) -> crate::Result<()> {
    let key = validated_key(&account_key)?;
    let file_path = path().await?;
    let mut file = read_file(&file_path).await;

    if file.accounts.remove(&key).is_some() {
        write_file(&file_path, &file).await?;
    }

    let state = State::get().await?;
    sqlx::query("DELETE FROM app_metadata WHERE key = ?")
        .bind(format!("{DB_KEY_PREFIX}{key}"))
        .execute(&state.pool)
        .await?;

    Ok(())
}

pub async fn export(
    account_key: String,
    destination: PathBuf,
) -> crate::Result<bool> {
    let key = validated_key(&account_key)?;
    let Some(profile) = get(key.clone()).await? else {
        return Ok(false);
    };

    let destination = if destination.extension().is_some() {
        destination
    } else {
        destination.with_extension("json")
    };

    if let Some(parent) = destination.parent() {
        fs::create_dir_all(parent).await?;
    }

    let exported = ExportedAccountProfile {
        kumo_account_settings: EXPORT_VERSION,
        account_key: key,
        exported_at: chrono::Utc::now().to_rfc3339(),
        profile,
    };

    fs::write(&destination, serde_json::to_vec_pretty(&exported)?).await?;

    Ok(true)
}

fn profile_from_export(value: Value) -> Option<ImportedAccountProfile> {
    if value.get("kumo_account_settings").is_some() {
        let account_key = value
            .get("account_key")
            .and_then(Value::as_str)
            .unwrap_or("imported")
            .to_string();
        if let Some(profile) = value.get("profile") {
            return Some(ImportedAccountProfile {
                account_key,
                profile: profile.clone(),
            });
        }
    }

    if let Some(accounts) =
        value.get("accounts").and_then(Value::as_object)
    {
        if accounts.len() == 1
            && let Some((key, profile)) = accounts.iter().next()
        {
            return Some(ImportedAccountProfile {
                account_key: key.clone(),
                profile: profile.clone(),
            });
        }

        return None;
    }

    if value.get("appearance").is_none() {
        return None;
    }

    let account_key = value
        .get("account")
        .and_then(|account| account.get("id"))
        .and_then(Value::as_str)
        .unwrap_or("imported")
        .to_string();
    Some(ImportedAccountProfile {
        account_key,
        profile: value,
    })
}

pub async fn import(source: PathBuf) -> crate::Result<ImportedAccountProfile> {
    let metadata = fs::metadata(&source).await?;

    if metadata.len() > MAX_IMPORT_BYTES {
        bail!(ErrorKind::InputError(
            "account settings file is too large".to_string()
        ));
    }

    let bytes = fs::read(&source).await?;
    let value: Value = serde_json::from_slice(&bytes).map_err(|_| {
        ErrorKind::InputError(
            "selected file is not a Kumo app account settings file"
                .to_string(),
        )
    })?;

    let Some(imported) = profile_from_export(value) else {
        bail!(ErrorKind::InputError(
            "selected file is not a Kumo app account settings file"
                .to_string()
        ));
    };

    if !imported.profile.is_object() {
        bail!(ErrorKind::InputError(
            "selected file is not a Kumo app account settings file"
                .to_string()
        ));
    }

    Ok(imported)
}
