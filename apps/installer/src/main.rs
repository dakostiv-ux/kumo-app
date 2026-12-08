#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use serde::Serialize;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use tauri::{AppHandle, Emitter};

const APP_NAME: &str = "Kumo app";
const LAUNCHER_FILE_NAME: &str = "Kumo app.exe";
const UNINSTALL_KEY: &str =
    r"HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\KumoApp";

const LAUNCHER_EXE: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../target/release/Kumo app.exe"
));

#[derive(Clone, Serialize)]
struct InstallProgress {
    percent: u8,
    stage: String,
}

fn emit(app: &AppHandle, percent: u8, stage: &str) {
    let _ = app.emit(
        "install-progress",
        InstallProgress {
            percent,
            stage: stage.to_owned(),
        },
    );
}

fn local_app_data() -> PathBuf {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\ProgramData"))
}

#[tauri::command]
fn default_install_dir() -> String {
    local_app_data()
        .join(APP_NAME)
        .to_string_lossy()
        .into_owned()
}

fn hidden_command(program: &str) -> Command {
    let mut command = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    command
}

fn run_powershell(script: &str) -> Result<(), String> {
    let status = hidden_command("powershell.exe")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-Command",
            script,
        ])
        .status()
        .map_err(|error| format!("Не вдалося запустити PowerShell: {error}"))?;
    if !status.success() {
        return Err("Не вдалося створити ярлики".to_owned());
    }
    Ok(())
}

fn ps_quote(path: &Path) -> String {
    path.to_string_lossy().replace('\'', "''")
}

fn create_shortcuts(
    exe: &Path,
    install_dir: &Path,
    desktop_shortcut: bool,
) -> Result<(), String> {
    let exe_q = ps_quote(exe);
    let dir_q = ps_quote(install_dir);
    let desktop_block = if desktop_shortcut {
        format!(
            "$desktop = [Environment]::GetFolderPath('Desktop'); \
             $shortcut = $shell.CreateShortcut((Join-Path $desktop '{APP_NAME}.lnk')); \
             $shortcut.TargetPath = '{exe_q}'; \
             $shortcut.WorkingDirectory = '{dir_q}'; \
             $shortcut.IconLocation = '{exe_q},0'; \
             $shortcut.Description = '{APP_NAME}'; \
             $shortcut.Save();"
        )
    } else {
        String::new()
    };
    let script = format!(
        "$shell = New-Object -ComObject WScript.Shell; \
         $startMenu = Join-Path ([Environment]::GetFolderPath('StartMenu')) 'Programs'; \
         $shortcut = $shell.CreateShortcut((Join-Path $startMenu '{APP_NAME}.lnk')); \
         $shortcut.TargetPath = '{exe_q}'; \
         $shortcut.WorkingDirectory = '{dir_q}'; \
         $shortcut.IconLocation = '{exe_q},0'; \
         $shortcut.Description = '{APP_NAME}'; \
         $shortcut.Save(); \
         {desktop_block}"
    );
    run_powershell(&script)
}

fn write_uninstaller(install_dir: &Path) {
    let script = format!(
        "$ErrorActionPreference = 'SilentlyContinue'\r\n\
         $desktop = [Environment]::GetFolderPath('Desktop')\r\n\
         Remove-Item (Join-Path $desktop '{APP_NAME}.lnk') -Force\r\n\
         $programs = Join-Path ([Environment]::GetFolderPath('StartMenu')) 'Programs'\r\n\
         Remove-Item (Join-Path $programs '{APP_NAME}.lnk') -Force\r\n\
         Remove-Item 'HKCU:\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\KumoApp' -Recurse -Force\r\n\
         Start-Sleep -Milliseconds 300\r\n\
         Set-Location $env:TEMP\r\n\
         Remove-Item '{dir}' -Recurse -Force\r\n",
        dir = ps_quote(install_dir)
    );
    let mut bytes = vec![0xEF, 0xBB, 0xBF];
    bytes.extend_from_slice(script.as_bytes());
    let _ = fs::write(install_dir.join("uninstall.ps1"), bytes);
}

fn register_uninstall(install_dir: &Path, exe: &Path) {
    let install_location = install_dir.to_string_lossy().into_owned();
    let icon = exe.to_string_lossy().into_owned();
    let uninstall_string = format!(
        "powershell.exe -NoProfile -ExecutionPolicy Bypass -File \"{install_location}\\uninstall.ps1\""
    );
    let entries = [
        ("DisplayName", APP_NAME.to_owned()),
        ("DisplayVersion", env!("CARGO_PKG_VERSION").to_owned()),
        ("Publisher", "Kumo".to_owned()),
        ("InstallLocation", install_location),
        ("DisplayIcon", icon),
        ("UninstallString", uninstall_string),
    ];
    for (name, value) in &entries {
        let _ = hidden_command("reg.exe")
            .args([
                "add",
                UNINSTALL_KEY,
                "/v",
                name,
                "/t",
                "REG_SZ",
                "/d",
                value,
                "/f",
            ])
            .status();
    }
    for name in ["NoModify", "NoRepair"] {
        let _ = hidden_command("reg.exe")
            .args([
                "add",
                UNINSTALL_KEY,
                "/v",
                name,
                "/t",
                "REG_DWORD",
                "/d",
                "1",
                "/f",
            ])
            .status();
    }
}

fn do_install(
    app: &AppHandle,
    install_dir: PathBuf,
    desktop_shortcut: bool,
    launch_after: bool,
) -> Result<(), String> {
    emit(app, 4, "Підготовка...");
    fs::create_dir_all(&install_dir)
        .map_err(|error| format!("Не вдалося створити папку: {error}"))?;

    let exe = install_dir.join(LAUNCHER_FILE_NAME);
    emit(app, 10, "Розпакування Kumo app...");
    let mut file = fs::File::create(&exe)
        .map_err(|error| format!("Не вдалося записати файли: {error}"))?;
    let total = LAUNCHER_EXE.len();
    let mut written = 0usize;
    const CHUNK: usize = 2 * 1024 * 1024;
    let mut last_percent = 10u8;
    while written < total {
        let end = (written + CHUNK).min(total);
        file.write_all(&LAUNCHER_EXE[written..end])
            .map_err(|error| format!("Не вдалося записати файли: {error}"))?;
        written = end;
        let percent = 10 + (written as u64 * 60 / total as u64) as u8;
        if percent > last_percent {
            last_percent = percent;
            emit(app, percent, "Розпакування Kumo app...");
        }
    }
    file.flush()
        .map_err(|error| format!("Не вдалося записати файли: {error}"))?;
    drop(file);

    emit(app, 74, "Створення ярликів...");
    create_shortcuts(&exe, &install_dir, desktop_shortcut)?;

    emit(app, 86, "Реєстрація в Windows...");
    write_uninstaller(&install_dir);
    register_uninstall(&install_dir, &exe);

    emit(app, 100, "Готово!");
    if launch_after {
        let _ = Command::new(&exe).spawn();
    }
    Ok(())
}

#[tauri::command]
async fn install(
    app: AppHandle,
    dir: String,
    desktop_shortcut: bool,
    launch_after: bool,
) -> Result<(), String> {
    if dir.trim().is_empty() {
        return Err("Оберіть папку встановлення".to_owned());
    }
    let install_dir = PathBuf::from(dir);
    tauri::async_runtime::spawn_blocking(move || {
        do_install(&app, install_dir, desktop_shortcut, launch_after)
    })
    .await
    .map_err(|error| format!("Помилка встановлення: {error}"))?
}

#[tauri::command]
fn launch_app(dir: String) -> Result<(), String> {
    let exe = PathBuf::from(dir).join(LAUNCHER_FILE_NAME);
    Command::new(&exe)
        .spawn()
        .map(|_| ())
        .map_err(|error| format!("Не вдалося запустити Kumo app: {error}"))
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![
            default_install_dir,
            install,
            launch_app
        ])
        .run(tauri::generate_context!())
        .expect("error while running Kumo app installer");
}
