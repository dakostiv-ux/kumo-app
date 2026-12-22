use std::time::Duration;

use crate::api::Result;
use crate::performance::{self, PerformanceSettings};

pub fn init<R: tauri::Runtime>() -> tauri::plugin::TauriPlugin<R> {
    tauri::plugin::Builder::new("performance")
        .invoke_handler(tauri::generate_handler![
            performance_settings_get,
            performance_settings_set,
            performance_trim_memory,
            performance_clean_cache_and_logs,
            performance_game_launched,
            performance_game_finished
        ])
        .build()
}

#[tauri::command]
pub fn performance_settings_get() -> PerformanceSettings {
    performance::get()
}

#[tauri::command]
pub fn performance_settings_set(
    settings: PerformanceSettings,
) -> Result<PerformanceSettings> {
    performance::set(settings)?;
    Ok(performance::get())
}

#[tauri::command]
pub fn performance_trim_memory() -> Result<()> {
    performance::trim_memory();
    Ok(())
}

#[tauri::command]
pub fn performance_clean_cache_and_logs() -> Result<()> {
    performance::clean_cache_and_logs()?;
    Ok(())
}

#[tauri::command]
pub fn performance_game_launched<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
) -> Result<()> {
    let settings = performance::get();
    performance::set_game_running(true);

    if settings.smooth_java_memory {
        performance::trim_memory();
    }

    if settings.close_after_game_start {
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(Duration::from_secs(5)).await;

            if performance::is_game_running() {
                tracing::info!(
                    "Closing launcher 5 seconds after Minecraft launch (performance setting)"
                );
                app.exit(0);
            }
        });
    }

    Ok(())
}

#[tauri::command]
pub fn performance_game_finished() -> Result<()> {
    performance::set_game_running(false);
    Ok(())
}
