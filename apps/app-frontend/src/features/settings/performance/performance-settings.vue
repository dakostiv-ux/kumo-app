<script setup lang="ts">
import { TagCategoryZapIcon } from '@modrinth/assets'
import {
	Button,
	defineMessages,
	injectNotificationManager,
	SettingsToggleCard,
	useVIntl,
} from '@modrinth/ui'
import { useMutation, useQuery, useQueryClient } from '@tanstack/vue-query'
import { invoke } from '@tauri-apps/api/core'
import { computed, ref } from 'vue'

import {
	DEFAULT_PERFORMANCE_SETTINGS,
	getPerformanceSettings,
	type PerformanceSettings,
	performanceSettingsKeys,
	performanceSettingsQueryOptions,
	setPerformanceSettings,
	trimProcessMemory,
} from '@/helpers/performance.ts'

const { formatMessage } = useVIntl()
const { handleError } = injectNotificationManager()
const queryClient = useQueryClient()

const messages = defineMessages({
	keepInBackgroundTitle: {
		id: 'app.settings.performance.keep-in-background.title',
		defaultMessage: 'Тримати в фоні (Швидкий запуск за <1 сек)',
	},
	keepInBackgroundDescription: {
		id: 'app.settings.performance.keep-in-background.description',
		defaultMessage:
			'Хрестик закриття вікна ховає лаунчер у системний трей, а не завершує процес. Повторний запуск ярлика або клік по іконці в треї повертає вікно менш ніж за секунду.',
	},
	recommended: {
		id: 'app.settings.performance.keep-in-background.recommended',
		defaultMessage: 'Рекомендовано',
	},
	keepInBackgroundTrayHint: {
		id: 'app.settings.performance.keep-in-background.tray-hint',
		defaultMessage:
			'У меню іконки в треї доступні «Відкрити Kumo app» та «Вийти повністю».',
	},
	ramCleanupTitle: {
		id: 'app.settings.performance.ram-cleanup.title',
		defaultMessage: 'Агресивне очищення оперативної пам’яті (RAM)',
	},
	ramCleanupDescription: {
		id: 'app.settings.performance.ram-cleanup.description',
		defaultMessage:
			'Під час запуску Minecraft лаунчер вивільняє невикористаний кеш інтерфейсу та фонових вкладок, щоб віддати максимум ОЗП самій грі.',
	},
	ramCleanupNow: {
		id: 'app.settings.performance.ram-cleanup.now',
		defaultMessage: 'Очистити пам’ять зараз',
	},
	ramCleanupRunning: {
		id: 'app.settings.performance.ram-cleanup.running',
		defaultMessage: 'Очищення…',
	},
	ecoModeTitle: {
		id: 'app.settings.performance.eco-mode.title',
		defaultMessage: 'Режим низького споживання у фоні (Eco-режим)',
	},
	ecoModeDescription: {
		id: 'app.settings.performance.eco-mode.description',
		defaultMessage:
			'Коли лаунчер згорнуто в трей або запущено гру, анімації інтерфейсу призупиняються, а фонові перевірки оновлень не виконуються, щоб знизити навантаження на процесор.',
	},
	gpuAccelerationTitle: {
		id: 'app.settings.performance.gpu-acceleration.title',
		defaultMessage: 'Апаратне прискорення інтерфейсу (GPU)',
	},
	gpuAccelerationDescription: {
		id: 'app.settings.performance.gpu-acceleration.description',
		defaultMessage:
			'Рендеринг вікна лаунчера через відеокарту. Вимкніть, якщо гра забирає всю відеопам’ять на слабких ПК. Зміна застосується після перезапуску лаунчера.',
	},
	restartRequired: {
		id: 'app.settings.performance.gpu-acceleration.restart-required',
		defaultMessage: 'Потрібен перезапуск лаунчера, щоб застосувати зміну.',
	},
	restartApp: {
		id: 'app.settings.performance.gpu-acceleration.restart',
		defaultMessage: 'Перезапустити лаунчер',
	},
	closeAfterGameStartTitle: {
		id: 'app.settings.performance.close-after-game-start.title',
		defaultMessage: 'Закривати лаунчер після запуску гри',
	},
	closeAfterGameStartDescription: {
		id: 'app.settings.performance.close-after-game-start.description',
		defaultMessage:
			'Через 5 секунд після старту Minecraft процес лаунчера повністю вивантажується з пам’яті. Це має пріоритет над фоновим режимом під час гри.',
	},
})

const settingsQuery = useQuery(performanceSettingsQueryOptions())
await settingsQuery.suspense()

const settings = computed(() => settingsQuery.data.value ?? DEFAULT_PERFORMANCE_SETTINGS)

type PerformanceSettingsPatch = Partial<PerformanceSettings>

const settingsMutation = useMutation({
	mutationKey: performanceSettingsKeys.update,
	scope: { id: 'performance-settings' },
	mutationFn: async (patch: PerformanceSettingsPatch) => {
		const nextSettings = { ...(await getPerformanceSettings()), ...patch }
		return await setPerformanceSettings(nextSettings)
	},
	onMutate: async (patch) => {
		await queryClient.cancelQueries({ queryKey: performanceSettingsKeys.all })
		const previousSettings = queryClient.getQueryData<PerformanceSettings>(
			performanceSettingsKeys.all,
		)
		if (previousSettings) {
			queryClient.setQueryData(performanceSettingsKeys.all, { ...previousSettings, ...patch })
		}
		return { previousSettings }
	},
	onError: (error, _patch, context) => {
		if (context?.previousSettings) {
			queryClient.setQueryData(performanceSettingsKeys.all, context.previousSettings)
		}
		handleError(error)
	},
	onSuccess: (nextSettings) =>
		queryClient.setQueryData(performanceSettingsKeys.all, nextSettings),
	onSettled: () => queryClient.invalidateQueries({ queryKey: performanceSettingsKeys.all }),
})

function updateSetting<K extends keyof PerformanceSettings>(
	key: K,
	value: PerformanceSettings[K],
): void {
	settingsMutation.mutate({ [key]: value })
}

const cleaningMemory = ref(false)

async function cleanMemoryNow(): Promise<void> {
	cleaningMemory.value = true
	try {
		queryClient.removeQueries({ predicate: (query) => query.getObserversCount() === 0 })
		await trimProcessMemory()
	} catch (error) {
		handleError(error)
	} finally {
		cleaningMemory.value = false
	}
}

const restarting = ref(false)

async function restartLauncher(): Promise<void> {
	restarting.value = true
	try {
		await invoke('restart_app')
	} catch (error) {
		restarting.value = false
		handleError(error)
	}
}
</script>

<template>
	<div class="flex flex-col gap-4">
		<SettingsToggleCard
			:model-value="settings.keep_in_background"
			:icon="TagCategoryZapIcon"
			:title="formatMessage(messages.keepInBackgroundTitle)"
			:description="formatMessage(messages.keepInBackgroundDescription)"
			@update:model-value="updateSetting('keep_in_background', $event)"
		>
			<template #title-suffix>
				<span
					class="inline-flex items-center gap-1 rounded-full border border-solid border-green bg-highlight-green px-2 py-0.5 text-xs font-semibold text-green"
				>
					⚡ {{ formatMessage(messages.recommended) }}
				</span>
			</template>
			<p class="text-sm text-secondary">
				{{ formatMessage(messages.keepInBackgroundTrayHint) }}
			</p>
		</SettingsToggleCard>

		<SettingsToggleCard
			:model-value="settings.aggressive_ram_cleanup"
			:title="formatMessage(messages.ramCleanupTitle)"
			:description="formatMessage(messages.ramCleanupDescription)"
			@update:model-value="updateSetting('aggressive_ram_cleanup', $event)"
		>
			<template #footer>
				<Button :disabled="cleaningMemory" @click="cleanMemoryNow">
					{{
						cleaningMemory
							? formatMessage(messages.ramCleanupRunning)
							: formatMessage(messages.ramCleanupNow)
					}}
				</Button>
			</template>
		</SettingsToggleCard>

		<SettingsToggleCard
			:model-value="settings.eco_mode"
			:title="formatMessage(messages.ecoModeTitle)"
			:description="formatMessage(messages.ecoModeDescription)"
			@update:model-value="updateSetting('eco_mode', $event)"
		/>

		<SettingsToggleCard
			:model-value="settings.gpu_acceleration"
			:title="formatMessage(messages.gpuAccelerationTitle)"
			:description="formatMessage(messages.gpuAccelerationDescription)"
			@update:model-value="updateSetting('gpu_acceleration', $event)"
		>
			<template #footer>
				<div class="flex flex-wrap items-center justify-between gap-3">
					<p class="m-0 text-sm text-secondary">
						{{ formatMessage(messages.restartRequired) }}
					</p>
					<Button :disabled="restarting" @click="restartLauncher">
						{{ formatMessage(messages.restartApp) }}
					</Button>
				</div>
			</template>
		</SettingsToggleCard>

		<SettingsToggleCard
			:model-value="settings.close_after_game_start"
			:title="formatMessage(messages.closeAfterGameStartTitle)"
			:description="formatMessage(messages.closeAfterGameStartDescription)"
			@update:model-value="updateSetting('close_after_game_start', $event)"
		/>
	</div>
</template>
