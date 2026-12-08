use crate::api::Result;
use theseus::prelude::*;

pub fn init<R: tauri::Runtime>() -> tauri::plugin::TauriPlugin<R> {
    tauri::plugin::Builder::new("account-profile")
        .invoke_handler(tauri::generate_handler![
            account_profile_path,
            account_profile_get,
            account_profile_save,
            account_profile_delete,
            account_profile_export,
            account_profile_import
        ])
        .build()
}

#[tauri::command]
pub async fn account_profile_path() -> Result<std::path::PathBuf> {
    Ok(account_profile::file_path().await?)
}

#[tauri::command]
pub async fn account_profile_get(
    account_key: String,
) -> Result<Option<serde_json::Value>> {
    Ok(account_profile::get(account_key).await?)
}

#[tauri::command]
pub async fn account_profile_save(
    account_key: String,
    profile: serde_json::Value,
) -> Result<()> {
    account_profile::save(account_key, profile).await?;
    Ok(())
}

#[tauri::command]
pub async fn account_profile_delete(account_key: String) -> Result<()> {
    account_profile::remove(account_key).await?;
    Ok(())
}

#[tauri::command]
pub async fn account_profile_export(
    account_key: String,
    path: std::path::PathBuf,
) -> Result<bool> {
    Ok(account_profile::export(account_key, path).await?)
}

#[tauri::command]
pub async fn account_profile_import(
    path: std::path::PathBuf,
) -> Result<account_profile::ImportedAccountProfile> {
    Ok(account_profile::import(path).await?)
}
