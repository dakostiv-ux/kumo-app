import { queryOptions } from '@tanstack/vue-query'
import { invoke } from '@tauri-apps/api/core'

export type CpuPriority = 'normal' | 'above_normal' | 'high' | 'below_normal'

export type PerformanceSettings = {
	keep_in_background: boolean
	cpu_priority: CpuPriority
	eco_mode: boolean
	smooth_java_memory: boolean
	gpu_acceleration: boolean
	close_after_game_start: boolean
}

export const DEFAULT_PERFORMANCE_SETTINGS: PerformanceSettings = {
	keep_in_background: false,
	cpu_priority: 'above_normal',
	eco_mode: true,
	smooth_java_memory: true,
	gpu_acceleration: true,
	close_after_game_start: false,
}

export const performanceSettingsKeys = {
	all: ['performance-settings'] as const,
	update: ['performance-settings-update'] as const,
}

export async function getPerformanceSettings(): Promise<PerformanceSettings> {
	return (await invoke('plugin:performance|performance_settings_get')) as PerformanceSettings
}

export async function setPerformanceSettings(
	settings: PerformanceSettings,
): Promise<PerformanceSettings> {
	return (await invoke('plugin:performance|performance_settings_set', {
		settings,
	})) as PerformanceSettings
}

export function performanceSettingsQueryOptions() {
	return queryOptions({
		queryKey: performanceSettingsKeys.all,
		networkMode: 'always',
		queryFn: getPerformanceSettings,
		staleTime: Infinity,
	})
}

export async function trimProcessMemory(): Promise<void> {
	await invoke('plugin:performance|performance_trim_memory')
}

export async function cleanCacheAndLogs(): Promise<void> {
	await invoke('plugin:performance|performance_clean_cache_and_logs')
}

export async function notifyGameLaunched(): Promise<void> {
	await invoke('plugin:performance|performance_game_launched')
}

export async function notifyGameFinished(): Promise<void> {
	await invoke('plugin:performance|performance_game_finished')
}
