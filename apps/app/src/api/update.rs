use crate::api::Result;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use std::sync::atomic::AtomicBool;
use std::time::Duration;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct UpdateManifest {
    pub version: String,
    pub channel: String,
    pub download_url: String,
    pub notes: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct UpdateCheckResult {
    pub update_available: bool,
    pub current_version: String,
    pub latest_version: String,
    pub channel: String,
    pub download_url: Option<String>,
    pub notes: Option<String>,
}

#[derive(Default)]
pub struct UpdateConfig {
    pub channel: std::sync::Mutex<String>,
    pub auto_download: AtomicBool,
}

#[tauri::command]
pub async fn update_check_for_updates(
    channel: String,
) -> Result<UpdateCheckResult> {
    let manifest_url = match channel.as_str() {
        "beta" => "https://dakostiv-ux.github.io/kumo-app/beta.json",
        _ => "https://dakostiv-ux.github.io/kumo-app/latest.json",
    };

    let client = Client::builder()
        .timeout(Duration::from_secs(5))
        .build()
        .map_err(|e| crate::api::CommandError::from(e))?;

    let current_version = crate::api::utils::get_app_version()
        .unwrap_or_else(|_| "1.0.0".to_string());

    let manifest: UpdateManifest = match client.get(manifest_url).send().await {
        Ok(response) => {
            if response.status().is_success() {
                response
                    .json()
                    .await
                    .map_err(|e| crate::api::CommandError::from(e))?
            } else {
                return Ok(UpdateCheckResult {
                    update_available: false,
                    current_version: current_version.clone(),
                    latest_version: current_version.clone(),
                    channel,
                    download_url: None,
                    notes: None,
                });
            }
        }
        Err(_) => {
            return Ok(UpdateCheckResult {
                update_available: false,
                current_version: current_version.clone(),
                latest_version: current_version,
                channel,
                download_url: None,
                notes: None,
            });
        }
    };

    let update_available = semver::Version::parse(&manifest.version)
        .ok()
        .and_then(|v| {
            semver::Version::parse(&current_version)
                .ok()
                .map(|cv| v > cv)
        })
        .unwrap_or(false);

    Ok(UpdateCheckResult {
        update_available,
        current_version,
        latest_version: manifest.version,
        channel,
        download_url: if update_available {
            Some(manifest.download_url)
        } else {
            None
        },
        notes: if update_available {
            Some(manifest.notes)
        } else {
            None
        },
    })
}

#[tauri::command]
pub async fn update_set_channel(channel: String) -> Result<()> {
    tracing::info!("Update channel set to: {channel}");
    Ok(())
}

#[tauri::command]
pub async fn update_set_auto_download(enabled: bool) -> Result<()> {
    tracing::info!("Auto download updates set to: {enabled}");
    Ok(())
}
