import { invoke } from '@tauri-apps/api/core'

import type {
	KumoPluginDetail,
	KumoPluginInfo,
	KumoPluginManifest,
} from './types'

export const pluginKeys = {
	all: ['kumo-plugins'] as const,
	list: () => [...pluginKeys.all, 'list'] as const,
	detail: (id: string) => [...pluginKeys.all, 'detail', id] as const,
}

/** Permissions granted to each installed plugin, keyed by plugin id. */
export const pluginPermissionMap = new Map<string, string[]>()

export async function listPlugins(): Promise<KumoPluginInfo[]> {
	const plugins = await invoke<KumoPluginInfo[]>('plugin:kumo-plugins|plugin_list')
	pluginPermissionMap.clear()
	for (const plugin of plugins) {
		pluginPermissionMap.set(plugin.id, plugin.permissions)
	}
	return plugins
}

export function getPlugin(id: string): Promise<KumoPluginDetail> {
	return invoke<KumoPluginDetail>('plugin:kumo-plugins|plugin_get', { id })
}

export function installPlugin(path: string): Promise<KumoPluginInfo> {
	return invoke<KumoPluginInfo>('plugin:kumo-plugins|plugin_install', { path })
}

export function setPluginEnabled(id: string, enabled: boolean): Promise<void> {
	return invoke<void>('plugin:kumo-plugins|plugin_set_enabled', { id, enabled })
}

export function uninstallPlugin(id: string): Promise<void> {
	return invoke<void>('plugin:kumo-plugins|plugin_uninstall', { id })
}

export function pluginHostHtmlPath(id: string): Promise<string> {
	return invoke<string>('plugin:kumo-plugins|plugin_host_html', { id })
}

export function pluginStorageGet(id: string, key: string): Promise<unknown> {
	return invoke<unknown>('plugin:kumo-plugins|plugin_storage_get', { id, key })
}

export function pluginStorageSet(
	id: string,
	key: string,
	value: unknown,
): Promise<void> {
	return invoke<void>('plugin:kumo-plugins|plugin_storage_set', {
		id,
		key,
		value: value === undefined ? null : value,
	})
}

export function manifestIconFile(manifest: KumoPluginManifest): string {
	return manifest.icon || 'logo.png'
}
