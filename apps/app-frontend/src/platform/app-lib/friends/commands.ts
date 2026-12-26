import { invoke } from '@tauri-apps/api/core'

export function setFriendsModuleEnabled(enabled: boolean): Promise<void> {
	return invoke('plugin:friends|friends_module_set_enabled', { enabled })
}
