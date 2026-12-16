export interface KumoPluginManifest {
	id: string
	name: string
	version: string
	author?: string
	description?: string
	entrypoint?: string
	icon?: string
	permissions?: string[]
}

export interface KumoPluginInfo {
	id: string
	name: string
	version: string
	author: string
	description: string
	enabled: boolean
	permissions: string[]
	entrypoint: string
	icon_file: string
	has_icon: boolean
	has_style: boolean
	dir: string
}

export interface KumoPluginDetail extends KumoPluginInfo {
	manifest: KumoPluginManifest
}

export interface PluginTabDefinition {
	id: string
	title: string
	icon?: string
}

export interface PluginWidgetDefinition {
	id: string
	title: string
	description?: string
}

export interface PluginButtonDefinition {
	id: string
	label: string
	icon?: string
}

export interface PluginTabContribution extends PluginTabDefinition {
	pluginId: string
}

export interface PluginWidgetContribution extends PluginWidgetDefinition {
	pluginId: string
}

export interface PluginButtonContribution extends PluginButtonDefinition {
	pluginId: string
}

export interface PluginSurfaceInit {
	manifest: KumoPluginManifest | null
	surface: string | null
	permissions: string[]
}
