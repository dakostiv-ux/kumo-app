<script setup lang="ts">
import { PackageIcon, TrashIcon } from '@modrinth/assets'
import {
	Button,
	defineMessages,
	injectNotificationManager,
	Toggle,
	useVIntl,
} from '@modrinth/ui'
import { confirm } from '@tauri-apps/plugin-dialog'
import { useMutation, useQuery, useQueryClient } from '@tanstack/vue-query'
import { convertFileSrc } from '@tauri-apps/api/core'
import { computed, onBeforeUnmount, onMounted, ref } from 'vue'
import { useRouter } from 'vue-router'

import { pickFile } from '@/platform/dialogs'
import {
	installPlugin,
	pluginKeys,
	setPluginEnabled,
	uninstallPlugin,
} from '@/features/plugins/service'
import {
	clearAllPluginRuntime,
	refreshPluginRuntimeState,
} from '@/features/plugins/runtime'
import type { KumoPluginInfo } from '@/features/plugins/types'

const { formatMessage } = useVIntl()
const { addNotification, handleError } = injectNotificationManager()
const queryClient = useQueryClient()
const router = useRouter()

const expandedPlugin = ref<string | null>(null)
const installing = ref(false)

const messages = defineMessages({
	title: {
		id: 'app.settings.plugins.title',
		defaultMessage: 'Plugins',
	},
	description: {
		id: 'app.settings.plugins.description',
		defaultMessage:
			'Install .plugin packages to extend Kumo app with custom tabs, widgets and buttons.',
	},
	install: {
		id: 'app.settings.plugins.install',
		defaultMessage: 'Install plugin',
	},
	installing: {
		id: 'app.settings.plugins.installing',
		defaultMessage: 'Installing…',
	},
	empty: {
		id: 'app.settings.plugins.empty',
		defaultMessage: 'No plugins installed yet.',
	},
	enabled: {
		id: 'app.settings.plugins.enabled',
		defaultMessage: 'Enabled',
	},
	disabled: {
		id: 'app.settings.plugins.disabled',
		defaultMessage: 'Disabled',
	},
	info: {
		id: 'app.settings.plugins.info',
		defaultMessage: 'Info',
	},
	hideInfo: {
		id: 'app.settings.plugins.hide-info',
		defaultMessage: 'Hide info',
	},
	delete: {
		id: 'app.settings.plugins.delete',
		defaultMessage: 'Delete',
	},
	deleteConfirm: {
		id: 'app.settings.plugins.delete-confirm',
		defaultMessage: "Delete plugin '{name}'? This cannot be undone.",
	},
	deleteConfirmTitle: {
		id: 'app.settings.plugins.delete-confirm-title',
		defaultMessage: 'Delete plugin',
	},
	installed: {
		id: 'app.settings.plugins.installed',
		defaultMessage: "Plugin '{name}' installed.",
	},
	installFailed: {
		id: 'app.settings.plugins.install-failed',
		defaultMessage: 'Failed to install plugin: {message}',
	},
	uninstalled: {
		id: 'app.settings.plugins.uninstalled',
		defaultMessage: "Plugin '{name}' removed.",
	},
	openDashboard: {
		id: 'app.settings.plugins.open-dashboard',
		defaultMessage: 'Open plugins page',
	},
	version: {
		id: 'app.settings.plugins.version',
		defaultMessage: 'Version',
	},
	author: {
		id: 'app.settings.plugins.author',
		defaultMessage: 'Author',
	},
	permissions: {
		id: 'app.settings.plugins.permissions',
		defaultMessage: 'Permissions',
	},
	noPermissions: {
		id: 'app.settings.plugins.no-permissions',
		defaultMessage: 'This plugin requests no special permissions.',
	},
	entrypoint: {
		id: 'app.settings.plugins.entrypoint',
		defaultMessage: 'Entrypoint',
	},
	location: {
		id: 'app.settings.plugins.location',
		defaultMessage: 'Location',
	},
})

const { data: plugins } = useQuery({
	queryKey: pluginKeys.list(),
	queryFn: refreshPluginRuntimeState,
})

const sortedPlugins = computed(() => plugins.value ?? [])

function pluginIcon(plugin: KumoPluginInfo): string {
	if (plugin.has_icon) {
		try {
			return convertFileSrc(`${plugin.dir}/${plugin.icon_file || 'logo.png'}`)
		} catch {
			return new URL('@/assets/skins/steve.png', import.meta.url).href
		}
	}
	return new URL('@/assets/skins/steve.png', import.meta.url).href
}

const installMutation = useMutation({
	mutationFn: async (path: string) => installPlugin(path),
	onSuccess: async (plugin) => {
		addNotification({
			title: formatMessage(messages.installed, { name: plugin.name }),
			type: 'success',
		})
		await queryClient.invalidateQueries({ queryKey: pluginKeys.all })
	},
	onError: handleError,
})

async function install(): Promise<void> {
	const path = await pickFile(['plugin'])
	if (!path) return
	installing.value = true
	try {
		await installMutation.mutateAsync(path)
	} finally {
		installing.value = false
	}
}

const toggleMutation = useMutation({
	mutationFn: async ({ id, enabled }: { id: string; enabled: boolean }) =>
		setPluginEnabled(id, enabled),
	onSuccess: async () => {
		await queryClient.invalidateQueries({ queryKey: pluginKeys.all })
	},
	onError: handleError,
})

const uninstallMutation = useMutation({
	mutationFn: async (plugin: KumoPluginInfo) => {
		const accepted = await confirm(formatMessage(messages.deleteConfirm, {
			name: plugin.name,
		}), {
			title: formatMessage(messages.deleteConfirmTitle),
			kind: 'info',
		})
		if (!accepted) return null
		return uninstallPlugin(plugin.id)
	},
	onSuccess: async (result, plugin) => {
		if (result === null) return
		clearAllPluginRuntime()
		addNotification({
			title: formatMessage(messages.uninstalled, { name: plugin.name }),
			type: 'success',
		})
		await queryClient.invalidateQueries({ queryKey: pluginKeys.all })
	},
	onError: handleError,
})

function toggleExpanded(plugin: KumoPluginInfo): void {
	expandedPlugin.value =
		expandedPlugin.value === plugin.id ? null : plugin.id
}

function onPluginInstalled(event: Event): void {
	const plugin = (event as CustomEvent<KumoPluginInfo>).detail
	addNotification({
		title: formatMessage(messages.installed, { name: plugin?.name ?? plugin?.id ?? '' }),
		type: 'success',
	})
	void queryClient.invalidateQueries({ queryKey: pluginKeys.all })
}

function onPluginInstallFailed(event: Event): void {
	const detail = (event as CustomEvent<{ message?: string }>).detail
	addNotification({
		title: formatMessage(messages.installFailed, {
			message: detail?.message ?? 'unknown error',
		}),
		type: 'error',
	})
	void queryClient.invalidateQueries({ queryKey: pluginKeys.all })
}

onMounted(() => {
	window.addEventListener('plugin-installed', onPluginInstalled)
	window.addEventListener('plugin-install-failed', onPluginInstallFailed)
})

onBeforeUnmount(() => {
	window.removeEventListener('plugin-installed', onPluginInstalled)
	window.removeEventListener('plugin-install-failed', onPluginInstallFailed)
})
</script>

<template>
	<div>
		<h2 class="m-0 text-xl font-semibold text-contrast">
			{{ formatMessage(messages.title) }}
		</h2>
		<p class="m-0 mt-1 text-secondary">
			{{ formatMessage(messages.description) }}
		</p>

		<div class="mt-4 flex items-center gap-3">
			<Button :disabled="installing" @click="install">
				{{
					formatMessage(
						installing ? messages.installing : messages.install,
					)
				}}
			</Button>
			<Button color="secondary" @click="router.push('/plugins')">
				{{ formatMessage(messages.openDashboard) }}
			</Button>
		</div>

		<div v-if="sortedPlugins.length === 0" class="mt-6 text-secondary">
			{{ formatMessage(messages.empty) }}
		</div>

		<div v-else class="mt-6 flex flex-col gap-3">
			<div
				v-for="plugin in sortedPlugins"
				:key="plugin.id"
				class="rounded-xl border border-solid border-surface-variant-03 bg-surface-variant-02 p-4"
			>
				<div class="flex items-center gap-4">
					<img
						v-if="pluginIcon(plugin)"
						:src="pluginIcon(plugin)!"
						:alt="plugin.name"
						class="h-12 w-12 rounded-lg object-cover"
						@error="(e) => (e.target.src = new URL('@/assets/skins/steve.png', import.meta.url).href)"
					/>
					<PackageIcon v-else class="h-12 w-12 text-secondary" />
					<div class="min-w-0 flex-1">
						<div class="flex items-center gap-2">
							<span class="truncate font-semibold text-contrast">
								{{ plugin.name }}
							</span>
							<span class="text-secondary text-sm">
								v{{ plugin.version }}
							</span>
						</div>
						<div v-if="plugin.author" class="text-secondary text-sm">
							{{ plugin.author }}
						</div>
						<div
							v-if="plugin.description"
							class="mt-1 line-clamp-2 text-secondary text-sm"
						>
							{{ plugin.description }}
						</div>
					</div>
					<div class="flex shrink-0 items-center gap-3">
						<span class="text-secondary text-sm">
							{{
								formatMessage(
									plugin.enabled ? messages.enabled : messages.disabled,
								)
							}}
						</span>
						<Toggle
							:id="`plugin-enabled-${plugin.id}`"
							:model-value="plugin.enabled"
							:aria-label="formatMessage(messages.enabled)"
							@update:model-value="
								toggleMutation.mutate({ id: plugin.id, enabled: $event })
							"
						/>
						<Button
							color="secondary"
							@click="toggleExpanded(plugin)"
						>
							{{
								formatMessage(
									expandedPlugin === plugin.id
										? messages.hideInfo
										: messages.info,
								)
							}}
						</Button>
						<IconButton
							:aria-label="formatMessage(messages.delete)"
							@click="uninstallMutation.mutate(plugin)"
						>
							<TrashIcon />
						</IconButton>
					</div>
				</div>

				<div
					v-if="expandedPlugin === plugin.id"
					class="mt-4 border-surface-variant-03 border-t pt-4 text-sm"
				>
					<div class="grid gap-2 sm:grid-cols-2">
						<div>
							<span class="text-secondary">{{ formatMessage(messages.version) }}:</span>
							{{ plugin.version }}
						</div>
						<div v-if="plugin.author">
							<span class="text-secondary">{{ formatMessage(messages.author) }}:</span>
							{{ plugin.author }}
						</div>
						<div>
							<span class="text-secondary">{{ formatMessage(messages.entrypoint) }}:</span>
							{{ plugin.entrypoint }}
						</div>
						<div class="truncate">
							<span class="text-secondary">{{ formatMessage(messages.location) }}:</span>
							{{ plugin.dir }}
						</div>
					</div>
					<div class="mt-3">
						<div class="text-secondary">
							{{ formatMessage(messages.permissions) }}:
						</div>
						<div
							v-if="plugin.permissions.length === 0"
							class="mt-1 text-secondary"
						>
							{{ formatMessage(messages.noPermissions) }}
						</div>
						<div v-else class="mt-1 flex flex-wrap gap-2">
							<span
								v-for="permission in plugin.permissions"
								:key="permission"
								class="rounded-md bg-surface-variant-03 px-2 py-1 font-mono text-xs"
							>
								{{ permission }}
							</span>
						</div>
					</div>
				</div>
			</div>
		</div>
	</div>
</template>
