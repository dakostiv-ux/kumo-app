import { useQuery, useQueryClient } from '@tanstack/vue-query'
import { computed, onMounted, onUnmounted, ref, watch } from 'vue'

import { useAppEvent } from '@/composables/use-app-event'
import {
	DEFAULT_PERFORMANCE_SETTINGS,
	notifyGameFinished,
	notifyGameLaunched,
	performanceSettingsQueryOptions,
	trimProcessMemory,
} from '@/helpers/performance'
import type { AppEvents } from '@/providers/app-events'

const ecoModeActive = ref(false)

/** Whether the UI is currently paused because of the Eco mode setting. */
export function isEcoModeActive(): boolean {
	return ecoModeActive.value
}

/**
 * Applies the performance settings that live in the frontend: Eco mode pausing
 * and aggressive memory cleanup when a game starts. Window level behaviour
 * (tray background mode, closing after launch) is handled in Rust.
 */
export function usePerformanceMode(
	events: AppEvents,
	handleError: (error: Error) => void = (error) => console.error(error),
) {
	const queryClient = useQueryClient()
	const settingsQuery = useQuery(performanceSettingsQueryOptions())
	const settings = computed(() => settingsQuery.data.value ?? DEFAULT_PERFORMANCE_SETTINGS)

	const gameRunning = ref(false)

	function applyEcoMode(): void {
		const shouldPause =
			settings.value.eco_mode && (gameRunning.value || document.visibilityState === 'hidden')

		ecoModeActive.value = shouldPause
		document.documentElement.classList.toggle('eco-mode', shouldPause)
	}

	async function releaseBackgroundCaches(): Promise<void> {
		queryClient.removeQueries({ predicate: (query) => query.getObserversCount() === 0 })
		await trimProcessMemory()
	}

	useAppEvent(
		'process',
		async (event) => {
			try {
				if (event.event === 'launched') {
					gameRunning.value = true
					applyEcoMode()

					if (settings.value.aggressive_ram_cleanup) {
						await releaseBackgroundCaches()
					}

					await notifyGameLaunched()
				} else if (event.event === 'finished') {
					gameRunning.value = false
					applyEcoMode()
					await notifyGameFinished()
				}
			} catch (error) {
				handleError(error instanceof Error ? error : new Error(String(error)))
			}
		},
		events,
	)

	watch(settings, applyEcoMode)

	onMounted(() => document.addEventListener('visibilitychange', applyEcoMode))
	onUnmounted(() => {
		document.removeEventListener('visibilitychange', applyEcoMode)
		document.documentElement.classList.remove('eco-mode')
		ecoModeActive.value = false
	})

	applyEcoMode()

	return { ecoModeActive, gameRunning }
}
