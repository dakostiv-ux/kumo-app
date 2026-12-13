<script setup lang="ts">
import { DownloadIcon, RefreshCwIcon } from '@modrinth/assets'
import { Button, Checkbox, useVIntl } from '@modrinth/ui'
import { defineEmits, defineProps, ref } from 'vue'

import { useUpdateCheck } from '@/composables/use-update-check'

interface Props {
	visible: boolean
	update: {
		version: string
		currentVersion: string
		notes: string
		downloadUrl: string
	} | null
}

const props = defineProps<Props>()
const emit = defineEmits<{ close: [] }>()

const { formatMessage } = useVIntl()
const { settings, checkForUpdates, skipUpdate, setAutoDownload, downloadAndInstall } =
	useUpdateCheck()

const checking = ref(false)

async function handleUpdateNow() {
	if (!props.update) return
	checking.value = true
	try {
		await downloadAndInstall(props.update.downloadUrl, props.update.version)
	} catch {
		// Fall back to opening download URL in browser
		window.open(props.update.downloadUrl, '_blank')
	} finally {
		checking.value = false
		emit('close')
	}
}

function handleLater() {
	skipUpdate()
	emit('close')
}

const messages = {
	updateAvailable: {
		id: 'app.update.available',
		defaultMessage: 'Доступна нова версія Kumo app!',
	},
	updateNow: {
		id: 'app.update.now',
		defaultMessage: 'Оновити зараз',
	},
	later: {
		id: 'app.update.later',
		defaultMessage: 'Пізніше',
	},
	autoDownload: {
		id: 'app.update.auto-download',
		defaultMessage: 'Завжди оновлювати автоматично',
	},
	currentVersion: {
		id: 'app.update.current-version',
		defaultMessage: 'Поточна версія: {version}',
	},
	newVersion: {
		id: 'app.update.new-version',
		defaultMessage: 'Нова версія: {version}',
	},
	channel: {
		id: 'app.update.channel',
		defaultMessage: 'Канал оновлень:',
	},
	stable: {
		id: 'app.update.channel.stable',
		defaultMessage: 'Стабільна версія',
	},
	beta: {
		id: 'app.update.channel.beta',
		defaultMessage: 'Бета-версія',
	},
}
</script>

<template>
	<Transition name="fade">
		<div
			v-if="visible"
			class="fixed inset-0 z-[100] flex items-center justify-center bg-black/40 backdrop-blur-sm"
			@click.self="emit('close')"
		>
			<div
				class="relative w-full max-w-md rounded-2xl border border-solid border-surface-4 bg-surface-2 p-6 shadow-2xl"
			>
				<div class="flex items-start gap-3">
					<div class="shrink-0 rounded-full bg-brand-highlight text-brand pt-0.5">
						<DownloadIcon class="size-5" />
					</div>
					<div class="flex-1">
						<h3 class="m-0 text-lg font-bold text-contrast">
							{{ formatMessage(messages.updateAvailable) }}
						</h3>
						<p class="m-0 mt-1 text-sm text-secondary">
							{{ formatMessage(messages.currentVersion, { version: update?.currentVersion ?? '' }) }}
						</p>
						<p class="m-0 mt-1 text-sm font-medium text-contrast">
							{{ formatMessage(messages.newVersion, { version: update?.version ?? '' }) }}
						</p>
						<p v-if="update?.notes" class="m-0 mt-2 text-xs text-secondary">
							{{ update.notes }}
						</p>
					</div>
				</div>

				<div class="mt-4 flex items-center gap-2 text-xs text-secondary">
					<Checkbox
						:model-value="settings.auto_download"
						@update:model-value="setAutoDownload"
					/>
					<label class="cursor-pointer select-none">{{ formatMessage(messages.autoDownload) }}</label>
				</div>

				<div class="mt-6 flex gap-2">
					<Button
						type="quiet"
						:disabled="checking"
						@click="handleLater"
					>
						{{ formatMessage(messages.later) }}
					</Button>
					<Button
						type="colored"
						color="brand"
						:disabled="checking"
						@click="handleUpdateNow"
					>
						<span v-if="checking" class="flex items-center gap-2">
							<RefreshCwIcon class="size-4 animate-spin" />
							{{ formatMessage(messages.updateNow) }}
						</span>
						<span v-else>{{ formatMessage(messages.updateNow) }}</span>
					</Button>
				</div>
			</div>
		</div>
	</Transition>
</template>

<style scoped>
.fade-enter-active,
.fade-leave-active {
	transition: opacity 0.2s ease;
}
.fade-enter-from,
.fade-leave-to {
	opacity: 0;
}
</style>
