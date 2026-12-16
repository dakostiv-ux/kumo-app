<script setup lang="ts">
import { injectNotificationManager } from '@modrinth/ui'
import { onBeforeUnmount, onMounted, ref, watch } from 'vue'

import {
	attachPluginFrameWindow,
	clearPluginContributions,
	getPluginHostUrl,
	registerPluginFrame,
	registerPluginHostServices,
	sendPluginInit,
	unregisterPluginFrame,
} from './runtime'
import type { KumoPluginInfo } from './types'

const props = defineProps<{
	plugin: KumoPluginInfo
	surface: string
}>()

const { addNotification } = injectNotificationManager()
registerPluginHostServices({
	notify: (notification) => {
		addNotification({
			title: notification.title,
			text: notification.text,
			type: notification.type as
				| 'error'
				| 'warning'
				| 'success'
				| 'info'
				| 'neutral'
				| undefined,
		})
	},
})

const iframe = ref<HTMLIFrameElement | null>(null)
const hostUrl = ref<string | null>(null)
let disposed = false

async function mount(): Promise<void> {
	if (!props.plugin.enabled) return
	hostUrl.value = null
	const url = await getPluginHostUrl(props.plugin.id)
	if (disposed || !props.plugin.enabled) return
	hostUrl.value = url
}

function onLoad(): void {
	const element = iframe.value
	if (!element?.contentWindow) return
	attachPluginFrameWindow(props.surface, props.plugin.id, element.contentWindow)
	sendPluginInit(props.surface, props.plugin.id, {
		manifest: {
			id: props.plugin.id,
			name: props.plugin.name,
			version: props.plugin.version,
			author: props.plugin.author,
			description: props.plugin.description,
			entrypoint: props.plugin.entrypoint,
		},
		surface: props.surface,
		permissions: props.plugin.permissions,
	})
}

onMounted(() => {
	registerPluginFrame(props.surface, props.plugin, null)
	void mount()
})

watch(
	() => [props.plugin.id, props.plugin.enabled] as const,
	() => {
		clearPluginContributions(props.plugin.id)
		void mount()
	},
)

onBeforeUnmount(() => {
	disposed = true
	unregisterPluginFrame(props.surface, props.plugin.id)
})
</script>

<template>
	<iframe
		v-if="hostUrl"
		ref="iframe"
		:sandbox="'allow-scripts'"
		:src="hostUrl"
		class="plugin-host-frame"
		@load="onLoad"
	/>
</template>

<style scoped>
.plugin-host-frame {
	width: 100%;
	height: 100%;
	border: none;
	background: transparent;
}
</style>
