<script setup lang="ts">
import { PackageIcon } from '@modrinth/assets'
import { Button, defineMessages, injectNotificationManager, useVIntl } from '@modrinth/ui'
import { useQuery, useQueryClient } from '@tanstack/vue-query'
import { convertFileSrc } from '@tauri-apps/api/core'
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'

import PluginHost from '@/features/plugins/plugin-host.vue'
import {
	clearAllPluginRuntime,
	pluginContributions,
	refreshPluginRuntimeState,
} from '@/features/plugins/runtime'
import { pluginKeys } from '@/features/plugins/service'
import { injectSettingsActions } from '@/features/settings/settings-actions'
import type { KumoPluginInfo } from '@/features/plugins/types'
import { useRootBreadcrumb } from '@/shared/breadcrumbs'

defineOptions({ name: 'PluginsPage' })

const { formatMessage } = useVIntl()
const { addNotification } = injectNotificationManager()
const queryClient = useQueryClient()
const settingsActions = injectSettingsActions()

const messages = defineMessages({
	heading: { id: 'app.plugins-page.heading', defaultMessage: 'Plugins' },
	subtitle: {
		id: 'app.plugins-page.subtitle',
		defaultMessage:
			'Extensions installed from .plugin packages. Manage them in Settings → System → Plugins.',
	},
	empty: {
		id: 'app.plugins-page.empty',
		defaultMessage: 'No plugin UI contributions yet.',
	},
	installed: {
		id: 'app.plugins-page.installed',
		defaultMessage: "Plugin '{name}' installed.",
	},
	installFailed: {
		id: 'app.plugins-page.install-failed',
		defaultMessage: 'Failed to install plugin: {message}',
	},
	manage: {
		id: 'app.plugins-page.manage',
		defaultMessage: 'Manage plugins',
	},
	noPlugins: {
		id: 'app.plugins-page.no-plugins',
		defaultMessage:
			'No plugins installed. Install a .plugin file from the settings page to see it here.',
	},
})

useRootBreadcrumb({
	slot: 'root',
	id: 'plugins',
	label: formatMessage(messages.heading),
	to: '/plugins',
	visual: { type: 'icon', component: PackageIcon },
})

const { data: plugins } = useQuery({
	queryKey: pluginKeys.list(),
	queryFn: refreshPluginRuntimeState,
})

const enabledPlugins = computed(
	() => (plugins.value ?? []).filter((plugin) => plugin.enabled),
)

const pluginById = computed(() => {
	const map = new Map<string, KumoPluginInfo>()
	for (const plugin of plugins.value ?? []) map.set(plugin.id, plugin)
	return map
})

const activeTab = ref<string | null>(null)

const tabs = computed(() => pluginContributions.tabs)
const widgets = computed(() => pluginContributions.widgets)
const buttons = computed(() => pluginContributions.buttons)

const visibleTabs = computed(() =>
	tabs.value.filter((tab) => {
		const plugin = pluginById.value.get(tab.pluginId)
		return plugin?.enabled
	}),
)
const visibleWidgets = computed(() =>
	widgets.value.filter((widget) => {
		const plugin = pluginById.value.get(widget.pluginId)
		return plugin?.enabled
	}),
)
const visibleButtons = computed(() =>
	buttons.value.filter((button) => {
		const plugin = pluginById.value.get(button.pluginId)
		return plugin?.enabled
	}),
)

function surfaceId(kind: string, id: string): string {
	return `${kind}:${id}`
}

function pluginFor(id: string): KumoPluginInfo | undefined {
	return pluginById.value.get(id)
}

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

watch(
	visibleTabs,
	(tabs) => {
		if (tabs.length > 0 && !activeTab.value) {
			activeTab.value = surfaceId(
				'tab',
				`${tabs[0].pluginId}:${tabs[0].id}`,
			)
		}
	},
	{ immediate: true },
)

function onPluginInstalled(event: Event): void {
	const plugin = (event as CustomEvent<KumoPluginInfo>).detail
	addNotification({
		title: formatMessage(messages.installed, {
			name: plugin?.name ?? plugin?.id ?? '',
		}),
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
	clearAllPluginRuntime()
})
</script>

<template>
	<div class="box-border h-full overflow-y-auto p-6">
		<div class="mx-auto flex w-full max-w-6xl flex-col gap-5">
			<header class="flex flex-wrap items-start justify-between gap-4">
				<div class="flex items-center gap-3">
					<div
						class="flex size-11 shrink-0 items-center justify-center rounded-xl bg-brand-highlight text-brand"
					>
						<PackageIcon class="size-6" />
					</div>
					<div>
						<h1 class="m-0 text-2xl font-bold text-contrast">
							{{ formatMessage(messages.heading) }}
						</h1>
						<p class="m-0 mt-0.5 text-sm text-secondary">
							{{ formatMessage(messages.subtitle) }}
						</p>
					</div>
				</div>
				<Button color="secondary" @click="settingsActions?.openPlugins()">
					{{ formatMessage(messages.manage) }}
				</Button>
			</header>

			<!-- Hidden bootstrap surfaces let each enabled plugin run its
			     entrypoint so it can register tabs, widgets and buttons. -->
			<div class="pointer-events-none absolute h-px w-px overflow-hidden opacity-0">
				<PluginHost
					v-for="plugin in enabledPlugins"
					:key="`bootstrap-${plugin.id}`"
					:plugin="plugin"
					:surface="`bootstrap:${plugin.id}`"
				/>
			</div>

			<div
				v-if="enabledPlugins.length === 0"
				class="rounded-xl border border-solid border-surface-variant-03 bg-surface-variant-02 p-6 text-secondary"
			>
				{{ formatMessage(messages.noPlugins) }}
			</div>

			<template v-else>
				<div
					v-if="visibleButtons.length > 0"
					class="flex flex-wrap items-center gap-2"
				>
					<div
						v-for="button in visibleButtons"
						:key="`${button.pluginId}:${button.id}`"
						class="h-9 w-40 overflow-hidden rounded-lg border border-solid border-surface-variant-03"
					>
						<PluginHost
							v-if="pluginFor(button.pluginId)"
							:plugin="pluginFor(button.pluginId)!"
							:surface="surfaceId('button', `${button.pluginId}:${button.id}`)"
						/>
					</div>
				</div>

				<div
					v-if="visibleTabs.length > 0"
					class="flex flex-col overflow-hidden rounded-xl border border-solid border-surface-variant-03 bg-surface-variant-01"
				>
					<div
						class="flex gap-1 border-surface-variant-03 border-b px-2 pt-2"
						role="tablist"
					>
						<button
							v-for="tab in visibleTabs"
							:key="`${tab.pluginId}:${tab.id}`"
							type="button"
							role="tab"
							class="rounded-t-lg px-4 py-2 text-sm font-medium transition-colors"
							:class="
								activeTab === surfaceId('tab', `${tab.pluginId}:${tab.id}`)
									? 'bg-surface-variant-02 text-contrast'
									: 'text-secondary hover:text-contrast'
							"
							@click="
								activeTab = surfaceId('tab', `${tab.pluginId}:${tab.id}`)
							"
						>
							{{ tab.title }}
						</button>
					</div>
					<div class="h-96 p-4">
						<template v-for="tab in visibleTabs" :key="`${tab.pluginId}:${tab.id}-host`">
							<PluginHost
								v-if="
									activeTab === surfaceId('tab', `${tab.pluginId}:${tab.id}`) &&
									pluginFor(tab.pluginId)
								"
								:plugin="pluginFor(tab.pluginId)!"
								:surface="surfaceId('tab', `${tab.pluginId}:${tab.id}`)"
							/>
						</template>
					</div>
				</div>

				<div v-if="visibleWidgets.length > 0" class="grid gap-4 sm:grid-cols-2">
					<div
						v-for="widget in visibleWidgets"
						:key="`${widget.pluginId}:${widget.id}`"
						class="flex flex-col overflow-hidden rounded-xl border border-solid border-surface-variant-03 bg-surface-variant-02"
					>
						<div class="border-surface-variant-03 border-b px-4 py-3">
							<h3 class="m-0 text-base font-semibold text-contrast">
								{{ widget.title }}
							</h3>
							<p v-if="widget.description" class="m-0 mt-0.5 text-secondary text-sm">
								{{ widget.description }}
							</p>
						</div>
						<div class="h-48">
							<PluginHost
								v-if="pluginFor(widget.pluginId)"
								:plugin="pluginFor(widget.pluginId)!"
								:surface="surfaceId('widget', `${widget.pluginId}:${widget.id}`)"
							/>
						</div>
					</div>
				</div>

				<div
					v-if="
						visibleTabs.length === 0 &&
						visibleWidgets.length === 0 &&
						visibleButtons.length === 0
					"
					class="rounded-xl border border-solid border-surface-variant-03 bg-surface-variant-02 p-6 text-secondary"
				>
					{{ formatMessage(messages.empty) }}
				</div>
			</template>
		</div>
	</div>
</template>
