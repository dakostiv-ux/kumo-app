//! Per-account settings snapshot management interface.

pub use crate::state::account_profile::ImportedAccountProfile;

use crate::state;

pub async fn file_path() -> crate::Result<std::path::PathBuf> {
    state::account_profile::path().await
}

pub async fn get(
    account_key: String,
) -> crate::Result<Option<serde_json::Value>> {
    state::account_profile::get(account_key).await
}

pub async fn save(
    account_key: String,
    profile: serde_json::Value,
) -> crate::Result<()> {
    state::account_profile::save(account_key, profile).await
}

pub async fn remove(account_key: String) -> crate::Result<()> {
    state::account_profile::remove(account_key).await
}

pub async fn export(
    account_key: String,
    destination: std::path::PathBuf,
) -> crate::Result<bool> {
    state::account_profile::export(account_key, destination).await
}

pub async fn import(
    source: std::path::PathBuf,
) -> crate::Result<ImportedAccountProfile> {
    state::account_profile::import(source).await
}
