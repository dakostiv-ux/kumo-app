use std::sync::OnceLock;

use tauri::plugin::TauriPlugin;
use theseus::prelude::{UserFriend, UserStatus};
use tokio::sync::watch;

use super::{friends_cloud, friends_local};

static MODULE_ENABLED: OnceLock<watch::Sender<bool>> = OnceLock::new();

fn module_state() -> &'static watch::Sender<bool> {
    MODULE_ENABLED.get_or_init(|| watch::channel(false).0)
}

pub(super) fn module_subscribe() -> watch::Receiver<bool> {
    module_state().subscribe()
}

#[tauri::command]
async fn friends_module_set_enabled(enabled: bool) {
    module_state().send_if_modified(|current| {
        if *current == enabled {
            return false;
        }
        *current = enabled;
        true
    });
    if let Ok(state) = theseus::State::get().await {
        state.presence.friends_socket.set_module_enabled(enabled);
    }
}

pub fn init<R: tauri::Runtime>() -> TauriPlugin<R> {
    tauri::plugin::Builder::new("friends")
        .invoke_handler(tauri::generate_handler![
            friends_module_set_enabled,
            friends,
            friend_statuses,
            add_friend,
            remove_friend,
            friends_local::local_friends_list,
            friends_local::local_friend_add,
            friends_local::lookup_minecraft_player,
            friends_local::local_friend_upsert_kumo,
            friends_local::local_friend_remove,
            friends_local::local_friend_update,
            friends_local::local_server_add,
            friends_local::local_server_remove,
            friends_local::friends_radar_scan,
            friends_local::friends_join,
            friends_local::friends_notifications_set,
            friends_local::friends_skin,
            friends_local::friends_build_manifest,
            friends_local::friends_apply_build,
            friends_local::friends_apply_servers,
            friends_local::friends_open_world_to_lan,
            friends_cloud::friends_cloud_status,
            friends_cloud::friends_cloud_chat,
            friends_cloud::friends_cloud_conversations,
            friends_cloud::friends_cloud_send,
            friends_cloud::friends_cloud_mark_read,
            friends_cloud::friends_cloud_set_active,
            friends_cloud::friends_cloud_typing,
            friends_cloud::friends_cloud_sync_build,
            friends_cloud::friends_cloud_sync_servers
        ])
        .setup(|app, _| {
            let app = app.clone();
            tauri::async_runtime::spawn(async move {
                crate::wait_for_deferred_startup().await;
                let mut enabled = module_subscribe();
                loop {
                    let active = *enabled.borrow_and_update();
                    if !active {
                        if enabled.changed().await.is_err() {
                            break;
                        }
                        continue;
                    }
                    tokio::select! {
                        _ = enabled.changed() => {}
                        _ = friends_cloud::run(app.clone()) => {}
                        _ = friends_local::run_monitor(app.clone()) => {}
                    }
                    friends_local::stop_all_tunnels();
                    friends_cloud::reset(&app);
                }
            });
            Ok(())
        })
        .build()
}

#[tauri::command]
pub async fn friends() -> crate::api::Result<Vec<UserFriend>> {
    Ok(theseus::friends::friends().await?)
}

#[tauri::command]
pub async fn friend_statuses() -> crate::api::Result<Vec<UserStatus>> {
    Ok(theseus::friends::friend_statuses().await?)
}

#[tauri::command]
pub async fn add_friend(user_id: &str) -> crate::api::Result<()> {
    Ok(theseus::friends::add_friend(user_id).await?)
}

#[tauri::command]
pub async fn remove_friend(user_id: &str) -> crate::api::Result<()> {
    Ok(theseus::friends::remove_friend(user_id).await?)
}
