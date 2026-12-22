//! Launcher performance settings.
//!
//! These settings describe how the launcher process itself behaves (tray
//! background mode, memory trimming, GPU rendering and closing after a game
//! launch), so they are persisted separately from the app database. Keeping them
//! in a small JSON file lets the GPU preference be applied before the webview
//! and the settings database are initialized.

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};

use serde::{Deserialize, Serialize};

const CONFIG_FILE_NAME: &str = "performance.json";
const DISABLE_GPU_ARGS: &str = "--disable-gpu --disable-gpu-compositing";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CpuPriority {
    Normal,
    AboveNormal,
    High,
    BelowNormal,
}

impl Default for CpuPriority {
    fn default() -> Self {
        Self::AboveNormal
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "snake_case")]
pub struct PerformanceSettings {
    pub keep_in_background: bool,
    pub cpu_priority: CpuPriority,
    pub eco_mode: bool,
    pub smooth_java_memory: bool,
    pub gpu_acceleration: bool,
    pub close_after_game_start: bool,
}

impl Default for PerformanceSettings {
    fn default() -> Self {
        Self {
            keep_in_background: false,
            cpu_priority: CpuPriority::AboveNormal,
            eco_mode: true,
            smooth_java_memory: true,
            gpu_acceleration: true,
            close_after_game_start: false,
        }
    }
}

static SETTINGS: OnceLock<Mutex<PerformanceSettings>> = OnceLock::new();
static GAME_RUNNING: AtomicBool = AtomicBool::new(false);

fn cache() -> &'static Mutex<PerformanceSettings> {
    SETTINGS.get_or_init(|| Mutex::new(PerformanceSettings::default()))
}

fn config_path() -> PathBuf {
    std::env::var_os("THESEUS_CONFIG_DIR")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .unwrap_or_else(|| {
            dirs::data_dir()
                .unwrap_or_else(std::env::temp_dir)
                .join(crate::APP_DATA_DIR_NAME)
        })
        .join(CONFIG_FILE_NAME)
}

fn read_from_disk() -> PerformanceSettings {
    let path = config_path();
    let Ok(contents) = fs::read_to_string(&path) else {
        return PerformanceSettings::default();
    };

    match serde_json::from_str(&contents) {
        Ok(settings) => settings,
        Err(error) => {
            tracing::warn!(
                "Failed to parse performance settings at {}: {error}",
                path.display()
            );
            PerformanceSettings::default()
        }
    }
}

/// Loads the saved performance settings and applies the GPU preference. Must be
/// called before the Tauri application (and its webview) is built.
pub fn init() {
    let settings = read_from_disk();
    *cache().lock().unwrap() = settings;
    apply_webview_preferences(settings);
}

pub fn get() -> PerformanceSettings {
    *cache().lock().unwrap()
}

pub fn set(settings: PerformanceSettings) -> crate::api::Result<()> {
    let path = config_path();

    if let Some(parent) = path.parent()
        && let Err(error) = fs::create_dir_all(parent)
    {
        tracing::warn!(
            "Failed to create performance settings directory {}: {error}",
            parent.display()
        );
    }

    let contents = serde_json::to_string_pretty(&settings)?;
    fs::write(&path, contents)?;
    *cache().lock().unwrap() = settings;

    Ok(())
}

fn apply_webview_preferences(settings: PerformanceSettings) {
    #[cfg(target_os = "windows")]
    if !settings.gpu_acceleration
        && std::env::var_os("WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS").is_none()
    {
        // SAFETY: called before any other threads are started, so mutating the
        // process environment cannot race with concurrent readers.
        unsafe {
            std::env::set_var(
                "WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS",
                DISABLE_GPU_ARGS,
            );
        }
        tracing::info!(
            "Hardware acceleration disabled; using software rendering"
        );
    }

    #[cfg(not(target_os = "windows"))]
    let _ = settings;
}

/// Frees unused pages from the launcher process, handing the memory back to the
/// operating system so Minecraft can use it instead.
pub fn trim_memory() {
    #[cfg(target_os = "windows")]
    {
        use windows::Win32::System::ProcessStatus::EmptyWorkingSet;
        use windows::Win32::System::Threading::{
            GetCurrentProcess, SetProcessWorkingSetSize,
        };

        // SAFETY: `GetCurrentProcess` returns a pseudo handle for this process,
        // which is valid for the lifetime of the process.
        unsafe {
            let process = GetCurrentProcess();

            if let Err(error) = EmptyWorkingSet(process) {
                tracing::warn!("Failed to empty working set: {error}");
            }

            if let Err(error) =
                SetProcessWorkingSetSize(process, usize::MAX, usize::MAX)
            {
                tracing::warn!("Failed to trim working set: {error}");
            }
        }
    }
}

pub fn apply_minecraft_priority(pid: u32) {
    #[cfg(target_os = "windows")]
    {
        use windows::Win32::System::Threading::{
            OpenProcess, SetPriorityClass, PROCESS_SET_INFORMATION,
            NORMAL_PRIORITY_CLASS, ABOVE_NORMAL_PRIORITY_CLASS, HIGH_PRIORITY_CLASS, BELOW_NORMAL_PRIORITY_CLASS,
        };
        let settings = get();
        let class = match settings.cpu_priority {
            CpuPriority::Normal => NORMAL_PRIORITY_CLASS,
            CpuPriority::AboveNormal => ABOVE_NORMAL_PRIORITY_CLASS,
            CpuPriority::High => HIGH_PRIORITY_CLASS,
            CpuPriority::BelowNormal => BELOW_NORMAL_PRIORITY_CLASS,
        };
        unsafe {
            if let Ok(handle) = OpenProcess(PROCESS_SET_INFORMATION, false, pid) {
                let _ = SetPriorityClass(handle, class);
                let _ = windows::Win32::Foundation::CloseHandle(handle);
            }
        }
    }
    #[cfg(not(target_os = "windows"))]
    let _ = pid;
}

pub fn clean_cache_and_logs() -> std::io::Result<()> {
    let base = dirs::data_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join(crate::APP_DATA_DIR_NAME);
    let logs_dir = base.join("logs");
    let crashes_dir = base.join("crashes");
    let caches_dir = base.join("caches");

    for dir in [logs_dir, crashes_dir, caches_dir] {
        if dir.exists() {
            let _ = fs::remove_dir_all(&dir);
            let _ = fs::create_dir_all(&dir);
        }
    }
    Ok(())
}

pub fn set_game_running(running: bool) {
    GAME_RUNNING.store(running, Ordering::Relaxed);
}

pub fn is_game_running() -> bool {
    GAME_RUNNING.load(Ordering::Relaxed)
}
