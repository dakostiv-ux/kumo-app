import { ref, watch, onMounted, type Ref, computed } from 'vue'
import { invoke } from '@tauri-apps/api/core'

import { isEcoModeActive } from '@/composables/use-performance-mode'

export type UpdateChannel = 'stable' | 'beta'

export interface UpdateCheckResult {
	update_available: boolean
	current_version: string
	latest_version: string
	channel: string
	download_url: string | null
	notes: string | null
}

export interface UpdateSettings {
	channel: UpdateChannel
	auto_download: boolean
	skipped_update: string | null
}

const UPDATE_CHANNEL_KEY = 'kumo-update-channel'
const AUTO_DOWNLOAD_KEY = 'kumo-auto-download'
const SKIPPED_UPDATE_KEY = 'kumo-skipped-update'

function loadSettings(): UpdateSettings {
	const channel = (localStorage.getItem(UPDATE_CHANNEL_KEY) as UpdateChannel) ?? 'stable'
	const auto_download = localStorage.getItem(AUTO_DOWNLOAD_KEY) === 'true'
	const skipped_update = localStorage.getItem(SKIPPED_UPDATE_KEY) ?? null
	return { channel, auto_download, skipped_update }
}

function saveSettings(settings: UpdateSettings) {
	localStorage.setItem(UPDATE_CHANNEL_KEY, settings.channel)
	localStorage.setItem(AUTO_DOWNLOAD_KEY, String(settings.auto_download))
	if (settings.skipped_update) {
		localStorage.setItem(SKIPPED_UPDATE_KEY, settings.skipped_update)
	} else {
		localStorage.removeItem(SKIPPED_UPDATE_KEY)
	}
}

export function useUpdateCheck() {
	const settings = ref<UpdateSettings>(loadSettings())
	const updateResult = ref<UpdateCheckResult | null>(null)
	const checking = ref(false)
	const showUpdateDialog = ref(false)

	const updateSkipped = computed(() => {
		if (!updateResult.value || !settings.value.skipped_update) return false
		return updateResult.value.latest_version === settings.value.skipped_update
	})

	async function checkForUpdates(force = false): Promise<void> {
		if (checking.value && !force) return
		if (!force && isEcoModeActive()) return
		checking.value = true
		try {
			const result: UpdateCheckResult = await invoke('plugin:update|update_check_for_updates', {
				channel: settings.value.channel,
			})
			updateResult.value = result

			if (result.update_available && !updateSkipped.value && settings.value.auto_download) {
				// Auto-download in background
				void downloadAndInstall(result.download_url ?? '', result.latest_version)
			} else if (result.update_available && !updateSkipped.value) {
				showUpdateDialog.value = true
			}
		} catch {
			// Silent fail - updates are best-effort
		} finally {
			checking.value = false
		}
	}

	async function downloadAndInstall(downloadUrl: string, version: string): Promise<void> {
		try {
			const rid: number = await invoke('plugin:updater|check_for_updates', {})
			await invoke('plugin:updater|download_update', { rid })
			await invoke('plugin:update|enqueue_update_for_installation', { rid })
		} catch {
			// If tauri updater fails, fall back to opening download URL
			void window.open(downloadUrl, '_blank')
		}
	}

	function skipUpdate() {
		if (updateResult.value) {
			settings.value.skipped_update = updateResult.value.latest_version
			saveSettings(settings.value)
			showUpdateDialog.value = false
		}
	}

	function setChannel(channel: UpdateChannel) {
		settings.value.channel = channel
		settings.value.skipped_update = null
		saveSettings(settings.value)
		showUpdateDialog.value = false
	}

	function setAutoDownload(enabled: boolean) {
		settings.value.auto_download = enabled
		saveSettings(settings.value)
	}

	onMounted(() => {
		// Check for updates on startup after a short delay
		setTimeout(() => void checkForUpdates(), 3000)
	})

	return {
		settings,
		updateResult,
		checking,
		showUpdateDialog,
		checkForUpdates,
		skipUpdate,
		setChannel,
		setAutoDownload,
		downloadAndInstall,
	}
}
