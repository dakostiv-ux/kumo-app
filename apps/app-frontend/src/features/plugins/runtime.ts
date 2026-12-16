import { convertFileSrc } from '@tauri-apps/api/core'
import { getVersion } from '@tauri-apps/api/app'
import { platform as getOsPlatform } from '@tauri-apps/plugin-os'
import { listen } from '@tauri-apps/api/event'
import { reactive } from 'vue'

import { setAccentColor } from '@/composables/use-accent-color.ts'

import {
	listPlugins,
	pluginHostHtmlPath,
	pluginPermissionMap,
	pluginStorageGet,
	pluginStorageSet,
} from './service'
import type {
	KumoPluginInfo,
	PluginButtonContribution,
	PluginSurfaceInit,
	PluginTabContribution,
	PluginWidgetContribution,
} from './types'

export interface PluginHostServices {
	notify: (notification: {
		title?: string
		text?: string
		type?: string
	}) => void
}

let hostServices: PluginHostServices | null = null

export function registerPluginHostServices(services: PluginHostServices): void {
	hostServices = services
}

export const pluginContributions = reactive({
	tabs: [] as PluginTabContribution[],
	widgets: [] as PluginWidgetContribution[],
	buttons: [] as PluginButtonContribution[],
})

export const pluginHostUrls = new Map<string, string>()
const hostUrlRequests = new Map<string, Promise<string>>()

export function getPluginHostUrl(pluginId: string): Promise<string> {
	const cached = pluginHostUrls.get(pluginId)
	if (cached) return Promise.resolve(cached)
	const pending = hostUrlRequests.get(pluginId)
	if (pending) return pending
	const request = pluginHostHtmlPath(pluginId).then((path) => {
		const url = convertFileSrc(path)
		pluginHostUrls.set(pluginId, url)
		hostUrlRequests.delete(pluginId)
		return url
	})
	hostUrlRequests.set(pluginId, request)
	return request
}

interface PluginFrame {
	pluginId: string
	manifest: Record<string, unknown> | null
	permissions: string[]
	contentWindow: Window | null
}

const frames = new Map<string, PluginFrame>()
let messageListenerInstalled = false

const PERMISSION_BY_METHOD: Record<string, string | null> = {
	'ui.registerTab': 'ui',
	'ui.registerWidget': 'ui',
	'ui.registerButton': 'ui',
	'ui.notify': 'notifications',
	'ui.setAccentColor': 'ui',
	'launcher.getInfo': 'launcher.info',
	'storage.get': 'storage',
	'storage.set': 'storage',
}

function ensureMessageListener(): void {
	if (messageListenerInstalled) return
	messageListenerInstalled = true
	window.addEventListener('message', handlePluginMessage)
}

function postToFrame(frameKey: string, message: Record<string, unknown>): void {
	const frame = frames.get(frameKey)
	frame?.contentWindow?.postMessage(
		{ __kumoPlugin: 1, ...message },
		'*',
	)
}

function respond(
	frameKey: string,
	id: string,
	result?: unknown,
	error?: string,
): void {
	postToFrame(frameKey, {
		kind: 'response',
		id,
		...(error ? { error } : { result: result ?? null }),
	})
}

function surfaceKeyFor(pluginId: string, surface: string): string {
	return `${pluginId}::${surface}`
}

export function registerPluginFrame(
	surface: string,
	plugin: KumoPluginInfo,
	contentWindow: Window | null,
): void {
	ensureMessageListener()
	const key = surfaceKeyFor(plugin.id, surface)
	frames.set(key, {
		pluginId: plugin.id,
		manifest: null,
		permissions: plugin.permissions,
		contentWindow,
	})
	pluginPermissionMap.set(plugin.id, plugin.permissions)
}

export function attachPluginFrameWindow(
	surface: string,
	pluginId: string,
	contentWindow: Window | null,
): void {
	for (const [key, frame] of frames) {
		if (key === surfaceKeyFor(pluginId, surface)) {
			frame.contentWindow = contentWindow
		}
	}
}

export function unregisterPluginFrame(
	surface: string,
	pluginId: string,
): void {
	frames.delete(surfaceKeyFor(pluginId, surface))
}

export function sendPluginInit(
	surface: string,
	pluginId: string,
	init: PluginSurfaceInit,
): void {
	postToFrame(surfaceKeyFor(pluginId, surface), {
		kind: 'event',
		event: 'init',
		payload: init,
	})
}

function findFrameBySource(source: MessageEventSource | null): {
	key: string
	frame: PluginFrame
} | null {
	if (!source) return null
	for (const [key, frame] of frames) {
		if (frame.contentWindow === source) return { key, frame }
	}
	return null
}

function upsertContribution<T extends { pluginId: string; id: string }>(
	list: T[],
	entry: T,
): void {
	const index = list.findIndex(
		(item) => item.pluginId === entry.pluginId && item.id === entry.id,
	)
	if (index >= 0) list[index] = entry
	else list.push(entry)
}

function removeContributions(pluginId: string): void {
	for (const list of [
		pluginContributions.tabs,
		pluginContributions.widgets,
		pluginContributions.buttons,
	]) {
		for (let i = list.length - 1; i >= 0; i--) {
			if (list[i].pluginId === pluginId) list.splice(i, 1)
		}
	}
}

export function clearPluginContributions(pluginId: string): void {
	removeContributions(pluginId)
}

export function clearAllPluginRuntime(): void {
	pluginContributions.tabs.length = 0
	pluginContributions.widgets.length = 0
	pluginContributions.buttons.length = 0
	pluginHostUrls.clear()
	hostUrlRequests.clear()
	frames.clear()
}

async function dispatchRequest(
	frameKey: string,
	frame: PluginFrame,
	method: string,
	args: unknown[],
): Promise<unknown> {
	const required = PERMISSION_BY_METHOD[method]
	if (required === undefined) {
		throw new Error(`Unknown plugin API method '${method}'`)
	}
	if (required !== null && !frame.permissions.includes(required)) {
		throw new Error(
			`Plugin '${frame.pluginId}' lacks the '${required}' permission`,
		)
	}

	switch (method) {
		case 'ui.registerTab': {
			const definition = args[0] as {
				id?: string
				title?: string
				icon?: string
			}
			if (!definition?.id || !definition?.title) {
				throw new Error('ui.registerTab requires { id, title }')
			}
			upsertContribution(pluginContributions.tabs, {
				pluginId: frame.pluginId,
				id: definition.id,
				title: definition.title,
				icon: definition.icon,
			})
			return null
		}
		case 'ui.registerWidget': {
			const definition = args[0] as {
				id?: string
				title?: string
				description?: string
			}
			if (!definition?.id || !definition?.title) {
				throw new Error('ui.registerWidget requires { id, title }')
			}
			upsertContribution(pluginContributions.widgets, {
				pluginId: frame.pluginId,
				id: definition.id,
				title: definition.title,
				description: definition.description,
			})
			return null
		}
		case 'ui.registerButton': {
			const definition = args[0] as {
				id?: string
				label?: string
				icon?: string
			}
			if (!definition?.id || !definition?.label) {
				throw new Error('ui.registerButton requires { id, label }')
			}
			upsertContribution(pluginContributions.buttons, {
				pluginId: frame.pluginId,
				id: definition.id,
				label: definition.label,
				icon: definition.icon,
			})
			return null
		}
		case 'ui.notify': {
			const notification = (args[0] ?? {}) as {
				title?: string
				text?: string
				type?: string
			}
			hostServices?.notify({
				title: notification.title,
				text: notification.text ?? notification.title,
				type:
					(notification.type as
						| 'error'
						| 'warning'
						| 'success'
						| 'info'
						| 'neutral') ?? 'info',
			})
			return null
		}
		case 'ui.setAccentColor': {
			const color = String(args[0] ?? '')
			if (!/^#(?:[0-9a-fA-F]{3}|[0-9a-fA-F]{6})$/.test(color)) {
				throw new Error('ui.setAccentColor requires a hex color like #38bdf8')
			}
			setAccentColor(color)
			return null
		}
		case 'launcher.getInfo': {
			return {
				version: await getVersion(),
				platform: getOsPlatform(),
			}
		}
		case 'storage.get': {
			return pluginStorageGet(frame.pluginId, String(args[0] ?? ''))
		}
		case 'storage.set': {
			await pluginStorageSet(frame.pluginId, String(args[0] ?? ''), args[1])
			return null
		}
		default:
			throw new Error(`Unhandled plugin API method '${method}'`)
	}
}

async function handlePluginMessage(event: MessageEvent): Promise<void> {
	const data = event.data as
		| {
				__kumoPlugin?: number
				kind?: string
				id?: string
				method?: string
				args?: unknown[]
		  }
		| null
	if (!data || data.__kumoPlugin !== 1) return
	const found = findFrameBySource(event.source)
	if (!found) return
	const { key, frame } = found

	if (data.kind === 'log') {
		console.debug(`[plugin:${frame.pluginId}]`, ...(data.args ?? []))
		return
	}

	if (data.kind !== 'request' || !data.id || !data.method) return

	try {
		const result = await dispatchRequest(
			key,
			frame,
			data.method,
			Array.isArray(data.args) ? data.args : [],
		)
		respond(key, data.id, result)
	} catch (error) {
		respond(
			key,
			data.id,
			undefined,
			error instanceof Error ? error.message : String(error),
		)
	}
}

/** Reloads the plugin list and refreshes per-plugin permissions used by the bridge. */
export async function refreshPluginRuntimeState(): Promise<
	KumoPluginInfo[]
> {
	const plugins = await listPlugins()
	return plugins
}

const PLUGIN_EVENT_INSTALLED = 'plugin-installed'
const PLUGIN_EVENT_FAILED = 'plugin-install-failed'

let tauriListenersInstalled = false

function dispatchPluginWindowEvent(name: string, detail: unknown): void {
	window.dispatchEvent(new CustomEvent(name, { detail }))
}

/**
 * Installs the Tauri-side listeners once. Called from the app entry point so
 * `.kmplugin` files opened via the OS file association are surfaced to any
 * mounted plugin UI through window CustomEvents.
 */
export function initPluginRuntime(): void {
	ensureMessageListener()
	if (tauriListenersInstalled) return
	tauriListenersInstalled = true

	void listen<KumoPluginInfo>(PLUGIN_EVENT_INSTALLED, (event) => {
		dispatchPluginWindowEvent(PLUGIN_EVENT_INSTALLED, event.payload)
	})
	void listen<{ path?: string; message?: string }>(
		PLUGIN_EVENT_FAILED,
		(event) => {
			dispatchPluginWindowEvent(PLUGIN_EVENT_FAILED, event.payload)
		},
	)
}
