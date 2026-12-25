use tauri::plugin::TauriPlugin;
use theseus::prelude::{UserFriend, UserStatus};

use super::{friends_cloud, friends_local};

pub fn init<R: tauri::Runtime>() -> TauriPlugin<R> {
    tauri::plugin::Builder::new("friends")
        .invoke_handler(tauri::generate_handler![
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
            let monitor_app = app.clone();
            tauri::async_runtime::spawn(async move {
                crate::wait_for_deferred_startup().await;
                friends_local::start_monitor_if_enabled(monitor_app).await;
            });
            let cloud_app = app.clone();
            tauri::async_runtime::spawn(async move {
                crate::wait_for_deferred_startup().await;
                friends_cloud::start(cloud_app);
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
