#![cfg_attr(
    all(not(debug_assertions), target_os = "windows"),
    windows_subsystem = "windows"
)]
#![recursion_limit = "256"]

use native_dialog::{DialogBuilder, MessageLevel};
use std::env;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;
use tauri::{Listener, Manager};
use tauri_plugin_fs::FsExt;
use theseus::prelude::*;

mod api;
mod performance;

/// Delay before background startup work begins after the main window appears.
const DEFERRED_STARTUP_DELAY: std::time::Duration =
    std::time::Duration::from_millis(500);

static WINDOW_SHOWN_TX: OnceLock<tokio::sync::watch::Sender<bool>> =
    OnceLock::new();

fn window_shown_tx() -> &'static tokio::sync::watch::Sender<bool> {
    WINDOW_SHOWN_TX.get_or_init(|| tokio::sync::watch::channel(false).0)
}

/// Waits until the frontend has shown the main window.
pub(crate) async fn wait_for_window_shown() {
    let mut receiver = window_shown_tx().subscribe();
    while !*receiver.borrow() {
        if receiver.changed().await.is_err() {
            break;
        }
    }
}

/// Waits for the main window to become visible, then gives the webview a
/// short grace period to paint before background work starts competing for I/O.
pub(crate) async fn wait_for_deferred_startup() {
    wait_for_window_shown().await;
    tokio::time::sleep(DEFERRED_STARTUP_DELAY).await;
}

/// Folder under the OS data directory (e.g. %APPDATA% on Windows).
const APP_DATA_DIR_NAME: &str = "KumoApp";
/// Previous data folder name, migrated automatically on first launch.
const LEGACY_APP_DATA_DIR_NAME: &str = "KumoLauncher";

#[cfg(target_os = "macos")]
mod macos;

#[cfg(feature = "updater")]
mod updater_impl;
#[cfg(not(feature = "updater"))]
mod updater_impl_noop;

// Should be called in launcher initialization
#[tracing::instrument(skip_all)]
#[tauri::command]
async fn initialize_state(
    app: tauri::AppHandle,
    events: tauri::ipc::Channel<tauri::ipc::InvokeResponseBody>,
) -> api::Result<()> {
    tracing::info!("Initializing app event state...");
    theseus::EventState::init(app.clone(), events).await?;

    tracing::info!("Initializing app state...");
    DirectoryInfo::migrate_app_data_dir(
        APP_DATA_DIR_NAME,
        LEGACY_APP_DATA_DIR_NAME,
    )
    .await;
    State::init(APP_DATA_DIR_NAME.to_owned()).await?;

    let state = State::get().await?;
    app.asset_protocol_scope()
        .allow_directory(state.directories.caches_dir(), true)?;
    app.asset_protocol_scope()
        .allow_directory(state.directories.caches_dir().join("icons"), true)?;
    app.asset_protocol_scope()
        .allow_directory(state.directories.icon_dir(), true)?;
    app.fs_scope()
        .allow_directory(state.directories.instances_dir(), true)?;

    tauri::async_runtime::spawn(async {
        wait_for_window_shown().await;
        tokio::time::sleep(std::time::Duration::from_secs(5)).await;
        if let Err(error) =
            theseus::minecraft_skins::prewarm_skin_previews().await
        {
            tracing::warn!("Failed to prewarm skin previews: {error}");
        }
    });

    Ok(())
}

// Should be call once Vue has mounted the app
#[tracing::instrument(skip_all)]
#[tauri::command]
fn show_window(app: tauri::AppHandle) {
    let Some(win) = app.get_window("main") else {
        tracing::error!("Main window is not available");
        return;
    };
    if let Err(e) = win.show() {
        tracing::error!("Cannot display application window: {e}");
        if let Err(error) = DialogBuilder::message()
            .set_level(MessageLevel::Error)
            .set_title("Initialization error")
            .set_text(format!(
                "Cannot display application window due to an error:\n{e}"
            ))
            .alert()
            .show()
        {
            tracing::error!(
                "Failed to show initialization error dialog: {error}"
            );
        }
    } else {
        let _ = win.set_focus();
        window_shown_tx().send_replace(true);
    }
}

#[tauri::command]
fn is_dev() -> bool {
    cfg!(debug_assertions)
}

#[tauri::command]
fn are_updates_enabled() -> bool {
    cfg!(feature = "updater")
        && env::var("MODRINTH_EXTERNAL_UPDATE_PROVIDER").is_err()
}

#[cfg(feature = "updater")]
pub use updater_impl::*;

#[cfg(not(feature = "updater"))]
pub use updater_impl_noop::*;

#[tauri::command]
fn restart_app(app: tauri::AppHandle) {
    app.restart();
}

#[derive(Default)]
struct RestartAfterPendingUpdate(AtomicBool);

#[tauri::command]
async fn set_restart_after_pending_update(
    should_restart: bool,
    restart: tauri::State<'_, RestartAfterPendingUpdate>,
) -> api::Result<()> {
    restart.0.store(should_restart, Ordering::Relaxed);
    Ok(())
}

/// Restores the main window from the system tray and brings it to the front.
fn show_main_window<R: tauri::Runtime>(app: &tauri::AppHandle<R>) {
    let Some(window) = app.get_window("main") else {
        return;
    };

    let _ = window.unminimize();
    let _ = window.show();
    let _ = window.set_focus();
}

// if Tauri app is called with arguments, then those arguments will be treated as commands
// ie: deep links or filepaths for .mrpacks
fn main() {
    match modrinth_sandbox::helper::run_default() {
        Ok(true) => return,
        Ok(false) => {}
        Err(error) => {
            eprintln!("Error running sandbox helper: {error:?}");
            std::process::exit(1);
        }
    }

    // Lets a second window run next to the main instance (chat testing).
    // It needs its own settings/DB and WebView2 profile, otherwise both
    // processes would share one account and one browser profile.
    let multi_instance = env::args().any(|arg| arg == "--multi-instance");
    if multi_instance {
        let profile_dir = dirs::data_dir()
            .unwrap_or_else(env::temp_dir)
            .join("KumoApp-multi");
        // SAFETY: no threads have been started yet, so mutating the
        // process environment here cannot race with other reads.
        unsafe {
            env::set_var("THESEUS_CONFIG_DIR", &profile_dir);
            env::set_var(
                "WEBVIEW2_USER_DATA_FOLDER",
                profile_dir.join("webview"),
            );
        }
    }

    theseus::install_crypto_provider();

    performance::init();

    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .expect("failed to create app async runtime");
    tauri::async_runtime::set(runtime.handle().clone());

    #[cfg(feature = "export-app-events")]
    theseus::export_app_event_bindings(
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../app-frontend/src/generated/app-events"),
    )
    .expect("failed to export app event TypeScript bindings");

    /*
        tracing is set based on the environment variable RUST_LOG=xxx, depending on the amount of logs to show
            ERROR > WARN > INFO > DEBUG > TRACE
        eg. RUST_LOG=info will show info, warn, and error logs
            RUST_LOG="theseus=trace" will show *all* messages but from theseus only (and not dependencies using similar crates)
            RUST_LOG="theseus=trace" will show *all* messages but from theseus only (and not dependencies using similar crates)

        Error messages returned to Tauri will display as traced error logs if they return an error.
        This will also include an attached span trace if the error is from a tracing error, and the level is set to info, debug, or trace

        on unix:
            RUST_LOG="theseus=trace" {run command}

    */

    let tauri_context = tauri::generate_context!();

    let _log_guard = theseus::start_logger(APP_DATA_DIR_NAME);

    if multi_instance {
        tracing::info!(
            "Multi-instance mode: single-instance plugin disabled and profile isolated"
        );
    }

    tracing::info!("Initialized tracing subscriber. Loading Kumo app!");

    let mut builder = tauri::Builder::default();

    #[cfg(target_os = "macos")]
    {
        builder = builder
            .menu(macos::menu::create)
            .on_menu_event(macos::menu::handle_event);
    }

    #[cfg(feature = "updater")]
    {
        use tauri_plugin_http::reqwest::header::{HeaderValue, USER_AGENT};
        use theseus::launcher_user_agent;
        builder = builder.plugin(
            tauri_plugin_updater::Builder::new()
                .header(
                    USER_AGENT,
                    HeaderValue::from_str(&launcher_user_agent()).unwrap(),
                )
                .unwrap()
                .build(),
        );
    }

    if !multi_instance {
        builder = builder.plugin(tauri_plugin_single_instance::init(
            |app, args, _cwd| {
                let mut deep_link: Option<String> = None;
                for arg in args.iter().skip(1) {
                    if deep_link.is_none() {
                        deep_link = Some(arg.clone());
                    }
                }
                if let Some(payload) = deep_link {
                    tracing::info!("Handling command-line deep link");
                    tauri::async_runtime::spawn(api::utils::handle_command(
                        payload,
                    ));
                }

                if let Some(win) = app.get_window("main") {
                    let _ = win.unminimize();
                    let _ = win.show();
                    let _ = win.set_focus();
                }
            },
        ));
    }

    builder = builder
        .plugin(tauri_plugin_http::init())
        .plugin(tauri_plugin_os::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_deep_link::init())
        .plugin(tauri_plugin_fs::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build());

    #[cfg(target_os = "windows")]
    {
        use windows::Win32::UI::WindowsAndMessaging::{
            SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
            SWP_NOZORDER, SetWindowPos,
        };

        // Refresh the hidden window's frame before window-state measures its client area.
        builder = builder.plugin(
            tauri::plugin::Builder::<_, ()>::new("window-frame")
                .on_window_ready(|window| {
                    if window.label() != "main" {
                        return;
                    }

                    let hwnd = match window.hwnd() {
                        Ok(hwnd) => hwnd,
                        Err(e) => {
                            tracing::warn!("Failed to get window handle: {e}");
                            return;
                        }
                    };

                    if let Err(e) = unsafe {
                        SetWindowPos(
                            hwnd,
                            None,
                            0,
                            0,
                            0,
                            0,
                            SWP_FRAMECHANGED
                                | SWP_NOACTIVATE
                                | SWP_NOMOVE
                                | SWP_NOSIZE
                                | SWP_NOZORDER,
                        )
                    } {
                        tracing::warn!("Failed to refresh window frame: {e}");
                    }
                })
                .build(),
        );
    }

    // DECORATIONS is intentionally not restored: the window is always
    // borderless and uses the in-app title bar.
    let window_state_flags = tauri_plugin_window_state::StateFlags::POSITION
        | tauri_plugin_window_state::StateFlags::SIZE
        | tauri_plugin_window_state::StateFlags::MAXIMIZED;

    // Separate window-state file so the second window does not restore
    // (and then overwrite) the main window's geometry.
    let window_state_file = if multi_instance {
        "app-window-state-multi.json"
    } else {
        "app-window-state.json"
    };

    builder = builder
        .plugin(
            tauri_plugin_window_state::Builder::default()
                .with_filename(window_state_file)
                .with_denylist(&["signin"])
                // Restoring VISIBLE would override the hidden startup window.
                .with_state_flags(window_state_flags)
                .build(),
        )
        .setup(|app| {
            // Heavy recovery, migrations, instance scanning, credential
            // refresh, and background services run after the main window is
            // shown so WebView2 rendering and the first paint stay fast.
            tauri::async_runtime::spawn(async move {
                wait_for_deferred_startup().await;
                match State::get().await {
                    Ok(state) => State::spawn_background_startup_tasks(state),
                    Err(error) => {
                        tracing::warn!(
                            "Failed to start deferred background tasks: {error}"
                        );
                    }
                }
            });

            #[cfg(target_os = "macos")]
            {
                let payload = macos::deep_link::get_or_init_payload(app);

                let mtx_copy = payload.payload;
                app.listen("deep-link://new-url", move |url| {
                    let mtx_copy_copy = mtx_copy.clone();
                    let request = url.payload().to_owned();

                    let actual_request =
                        serde_json::from_str::<Vec<String>>(&request)
                            .ok()
                            .map(|mut x| x.remove(0))
                            .unwrap_or(request);

                    tauri::async_runtime::spawn(async move {
                        tracing::info!("Handling macOS deep link");

                        let mut payload = mtx_copy_copy.lock().await;
                        if payload.is_none() {
                            *payload = Some(actual_request.clone());
                        }

                        let _ =
                            api::utils::handle_command(actual_request).await;
                    });
                });
            };

            #[cfg(not(target_os = "macos"))]
            app.listen("deep-link://new-url", |url| {
                let payload = url.payload().to_owned();
                tracing::info!("Handling deep link");
                tauri::async_runtime::spawn(api::utils::handle_command(
                    payload,
                ));
            });

            #[cfg(not(target_os = "linux"))]
            if let Some(window) = app.get_window("main")
                && let Err(e) = window.set_shadow(true)
            {
                tracing::warn!("Failed to set window shadow: {e}");
            }

            // Global shortcut: Alt+K toggles main window visibility
            use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut};
            if let Ok(shortcut) = "alt+k".parse::<Shortcut>() {
                if let Err(e) = app.global_shortcut().on_shortcut(shortcut, move |app, _shortcut, _event| {
                    if let Some(window) = app.get_window("main") {
                        let visible = window.is_visible().unwrap_or(false);
                        let _ = if visible { window.hide() } else { window.show() };
                    }
                }) {
                    tracing::warn!("Failed to register Alt+K shortcut: {e}");
                }
            }

            // Keep the launcher in the system tray when the user closes the
            // window, unless background mode is disabled in Settings.
            if let Some(window) = app.get_window("main") {
                let main_window = window.clone();
                window.on_window_event(move |event| {
                    if let tauri::WindowEvent::CloseRequested { api, .. } = event
                        && performance::get().keep_in_background
                    {
                        api.prevent_close();
                        let _ = main_window.hide();
                        performance::trim_memory();
                        tracing::info!(
                            "Launcher hidden to the system tray (background mode)"
                        );
                    }
                });
            }

            // System tray icon with quick actions
            use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder};

            let open_item = tauri::menu::MenuItem::with_id(
                app,
                "tray-open",
                "Відкрити Kumo app",
                true,
                None::<&str>,
            );
            let quit_item = tauri::menu::MenuItem::with_id(
                app,
                "tray-quit",
                "Вийти повністю",
                true,
                None::<&str>,
            );

            let tray_menu = match (open_item, quit_item) {
                (Ok(open_item), Ok(quit_item)) => {
                    tauri::menu::Menu::with_items(app, &[&open_item, &quit_item])
                        .ok()
                }
                _ => {
                    tracing::warn!("Failed to create system tray menu items");
                    None
                }
            };

            let mut tray = TrayIconBuilder::new()
                .tooltip("Kumo app")
                .show_menu_on_left_click(false)
                .on_menu_event(|app, event| match event.id().as_ref() {
                    "tray-open" => show_main_window(app),
                    "tray-quit" => {
                        tracing::info!("Quitting Kumo app from the system tray");
                        app.exit(0);
                    }
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let tauri::tray::TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event {
                        show_main_window(tray.app_handle());
                    }
                });

            if let Some(icon) = app.default_window_icon() {
                tray = tray.icon(icon.clone());
            } else {
                tracing::warn!("Default window icon is unavailable for the tray");
            }

            if let Some(menu) = &tray_menu {
                tray = tray.menu(menu);
            }

            if let Err(e) = tray.build(app) {
                tracing::warn!("Failed to create tray icon: {e}");
            }

            Ok(())
        });

    builder = builder
        .plugin(api::account_profile::init())
        .plugin(api::auth::init())
        .plugin(api::mr_auth::init())
        .plugin(api::onboarding_checklist::init())
        .plugin(api::import::init())
        .plugin(api::install::init())
        .plugin(api::instance::init())
        .plugin(api::logs::init())
        .plugin(api::jre::init())
        .plugin(api::metadata::init())
        .plugin(api::minecraft_skins::init())
        .plugin(api::performance::init())
        .plugin(api::horizon::init())
        .plugin(api::minecraft_rust::init())
        .plugin(api::process::init())
        .plugin(api::reports::init())
        .plugin(api::settings::init())
        .plugin(api::shortcuts::init())
        .plugin(api::tags::init())
        .plugin(api::translation::init())
        .plugin(api::users::init())
        .plugin(api::utils::init())
        .plugin(api::cache::init())
        .plugin(api::files::init())
        .plugin(api::ads::init())
        .plugin(api::friends::init())
        .plugin(api::cross_launcher::init())
        .plugin(api::worlds::init())
        .manage(PendingUpdateData::default())
        .manage(RestartAfterPendingUpdate::default())
        .invoke_handler(tauri::generate_handler![
            initialize_state,
            is_dev,
            are_updates_enabled,
            get_update_size,
            enqueue_update_for_installation,
            remove_enqueued_update,
            set_restart_after_pending_update,
            show_window,
            restart_app,
            api::update::update_check_for_updates,
            api::update::update_set_channel,
            api::update::update_set_auto_download,
        ]);

    tracing::info!("Initializing app...");
    let app = builder.build(tauri_context);

    match app {
        Ok(app) => {
            app.run(|app, event| {
                #[cfg(not(any(feature = "updater", target_os = "macos")))]
                let _ = app;

                if matches!(&event, tauri::RunEvent::ExitRequested { .. })
                    && let Err(error) = tauri::async_runtime::block_on(
                        theseus::minecraft_skins::flush_pending_skin_change(),
                    )
                {
                    tracing::warn!(
                        "Failed to flush pending Minecraft skin change before exit: {error}"
                    );
                }

                if matches!(&event, tauri::RunEvent::ExitRequested { .. })
                    && !tauri::async_runtime::block_on(
                        theseus::analytics::drain_events(
                            std::time::Duration::from_secs(2),
                        ),
                    )
                {
                    tracing::warn!(
                        "Failed to send queued analytics events before exit"
                    );
                }

                #[cfg(feature = "updater")]
                if matches!(&event, tauri::RunEvent::Exit) {
                    let update_data = app.state::<PendingUpdateData>().inner();
                    let should_restart = app
                        .state::<RestartAfterPendingUpdate>()
                        .0
                        .load(Ordering::Relaxed);
                    if let Some((update, data)) = &*update_data.0.lock().unwrap()
                    {
                        fn set_changelog_toast(version: Option<String>) {
                            let toast_result: theseus::Result<()> = tauri::async_runtime::block_on(async move {
                                let mut settings = settings::get().await?;
                                settings.pending_update_toast_for_version = version;
                                settings::set(settings).await?;
                                Ok(())
                            });
                            if let Err(e) = toast_result {
                                tracing::warn!(
                                    "Failed to set pending_update_toast: {e}"
                                )
                            }
                        }

						let current_version = &app.package_info().version;
						let mut version_parts = update.version.split('.');
						let major = version_parts.next().and_then(|part| part.parse::<u64>().ok());
						let minor = version_parts.next().and_then(|part| part.parse::<u64>().ok());
						let is_major_update = major.zip(minor).is_some_and(|version| {
							version > (current_version.major, current_version.minor)
						});
						set_changelog_toast(is_major_update.then(|| update.version.clone()));
                        let update = if should_restart {
                            (**update).clone()
                        } else {
                            (**update).clone().restart_after_install(false)
                        };
                        match update.install(data) {
                            Ok(()) => {
                                if should_restart {
                                    tracing::info!(
                                        "Pending update installed successfully (version {}); restarting because user requested reload",
                                        update.version
                                    );
                                    app.restart();
                                } else {
                                    tracing::info!(
                                        "Pending update installed successfully (version {}); exiting without relaunch (user did not request reload)",
                                        update.version
                                    );
                                }
                            }
                            Err(e) => {
                                tracing::error!(
                                    "Pending update install failed (version {}): {e}",
                                    update.version
                                );
                                set_changelog_toast(None);

                                if let Err(error) = DialogBuilder::message()
                                    .set_level(MessageLevel::Error)
                                    .set_title("Update error")
                                    .set_text(format!("Failed to install update due to an error:\n{e}"))
                                    .alert()
                                    .show()
                                {
                                    tracing::error!(
                                        "Failed to show update error dialog: {error}"
                                    );
                                }
                            }
                        }
                    }
                }
                #[cfg(target_os = "macos")]
                if let tauri::RunEvent::Opened { urls } = event {
                    tracing::info!("Handling webview open {urls:?}");

                    let file = urls
                        .into_iter()
                        .find_map(|url| url.to_file_path().ok());

                    if let Some(file) = file {
                        let payload =
                            macos::deep_link::get_or_init_payload(app);

                        let mtx_copy = payload.payload;
                        let request = file.to_string_lossy().to_string();
                        tauri::async_runtime::spawn(async move {
                            let mut payload = mtx_copy.lock().await;
                            if payload.is_none() {
                                *payload = Some(request.clone());
                            }

                            let _ = api::utils::handle_command(request).await;
                        });
                    }
                }
            });
        }
        Err(e) => {
            tracing::error!("Error while running tauri application: {:?}", e);

            #[cfg(target_os = "windows")]
            {
                // tauri doesn't expose runtime errors, so matching a string representation seems like the only solution
                if format!("{e:?}").contains(
                    "Runtime(CreateWebview(WebView2Error(WindowsError",
                ) {
                    if let Err(error) = DialogBuilder::message()
                        .set_level(MessageLevel::Error)
                        .set_title("Initialization error")
                        .set_text("Your Microsoft Edge WebView2 installation is corrupt.\n\nMicrosoft Edge WebView2 is required to run Modrinth App.\n\nLearn how to repair it at https://support.modrinth.com/en/articles/8797765-corrupted-microsoft-edge-webview2-installation")
                        .alert()
                        .show()
                    {
                        tracing::error!(
                            "Failed to show WebView2 error dialog: {error}"
                        );
                    }

                    std::process::exit(1);
                }
            }

            if let Err(error) = DialogBuilder::message()
                .set_level(MessageLevel::Error)
                .set_title("Initialization error")
                .set_text(format!(
                    "Cannot initialize application due to an error:\n{e:?}"
                ))
                .alert()
                .show()
            {
                tracing::error!(
                    "Failed to show initialization error dialog: {error}"
                );
            }

            tracing::error!("Error while running tauri application: {:?}", e);
            std::process::exit(1);
        }
    }
}

#[cfg(test)]
mod tests {
    /// Builds a TLS config the way crates relying on rustls's process-level
    /// provider do (e.g. async-tungstenite for the friends socket), with the
    /// app's full dependency graph. This only fails here, not in app-lib's
    /// own tests, because a conflicting provider feature can come from
    /// unifying app-lib's dependencies with the Tauri plugins'.
    #[test]
    fn rustls_process_provider_is_resolvable() {
        let _ = rustls::ClientConfig::builder();
    }
}
