<script setup lang="ts">
import {
	Button,
	defineMessages,
	injectNotificationManager,
	SettingsToggleCard,
	useVIntl,
} from '@modrinth/ui'
import { useMutation, useQuery, useQueryClient } from '@tanstack/vue-query'
import { computed, ref } from 'vue'

import {
	cleanCacheAndLogs,
	DEFAULT_PERFORMANCE_SETTINGS,
	getPerformanceSettings,
	performanceSettingsKeys,
	performanceSettingsQueryOptions,
	setPerformanceSettings,
} from '@/helpers/performance'
import type { CpuPriority, PerformanceSettings } from '@/helpers/performance'

const { formatMessage } = useVIntl()
const { handleError, addNotification } = injectNotificationManager()
const queryClient = useQueryClient()

const messages = defineMessages({
	keepInBackgroundTitle: {
		id: 'app.settings.optimization.keep-in-background.title',
		defaultMessage: 'Миттєвий старт із фону (Бета)',
	},
	keepInBackgroundDescription: {
		id: 'app.settings.optimization.keep-in-background.description',
		defaultMessage:
			'Якщо закрити вікно, лаунчер не вимикається повністю, а ховається в трей і скидає зайве з оперативної пам’яті. Коли знову натиснеш на іконку, одразу відкриється Головне меню без довгого завантаження.',
	},
	cpuPriorityTitle: {
		id: 'app.settings.optimization.cpu-priority.title',
		defaultMessage: 'Пріоритет процесора для Minecraft (Бета)',
	},
	cpuPriorityDescription: {
		id: 'app.settings.optimization.cpu-priority.description',
		defaultMessage:
			'Тут можна вказати, скільки потужності процесора віддавати грі. Став Високий, якщо хочеш менше лагів при генерації нових чанків, або лишай Звичайний, коли паралельно відкритий браузер чи Discord.',
	},
	ecoModeTitle: {
		id: 'app.settings.optimization.eco-mode.title',
		defaultMessage: 'Тихий режим під час гри',
	},
	ecoModeDescription: {
		id: 'app.settings.optimization.eco-mode.description',
		defaultMessage:
			'Щойно запускається сам Minecraft, лаунчер ставить на паузу всі свої анімації та фонові перевірки. Він просто чекає, поки ти дограєш, і не краде FPS.',
	},
	smoothJavaMemoryTitle: {
		id: 'app.settings.optimization.smooth-java-memory.title',
		defaultMessage: 'Плавна робота пам’яті Java',
	},
	smoothJavaMemoryDescription: {
		id: 'app.settings.optimization.smooth-java-memory.description',
		defaultMessage:
			'Автоматично додає перевірені налаштування очищення пам’яті, щоб гра не смикалася кожні кілька секунд. Якщо ти вже прописав свої аргументи запуску вручну, лаунчер їх не чіпатиме.',
	},
	cleanCacheTitle: {
		id: 'app.settings.optimization.clean-cache.title',
		defaultMessage: 'Очищення старого сміття',
	},
	cleanCacheDescription: {
		id: 'app.settings.optimization.clean-cache.description',
		defaultMessage:
			'Кнопка Очистити кеш і логи прибирає старі звіти про вильоти, текстові логи та недокачані тимчасові файли, щоб звільнити місце на диску. Усі твої світи, моди, шейдери й налаштування залишаться на місці.',
	},
	cleanCacheButton: {
		id: 'app.settings.optimization.clean-cache.button',
		defaultMessage: 'Очистити кеш і логи',
	},
	cleanCacheSuccess: {
		id: 'app.settings.optimization.clean-cache.success',
		defaultMessage: 'Кеш і логи успішно очищено',
	},
	priorityNormal: { id: 'app.settings.optimization.priority.normal', defaultMessage: 'Звичайний' },
	priorityAboveNormal: {
		id: 'app.settings.optimization.priority.above-normal',
		defaultMessage: 'Вище середнього',
	},
	priorityHigh: { id: 'app.settings.optimization.priority.high', defaultMessage: 'Високий' },
	priorityBelowNormal: {
		id: 'app.settings.optimization.priority.below-normal',
		defaultMessage: 'Нижче середнього',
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

const cleaning = ref(false)

async function cleanNow(): Promise<void> {
	cleaning.value = true
	try {
		await cleanCacheAndLogs()
		addNotification({
			type: 'success',
			title: formatMessage(messages.cleanCacheSuccess),
		})
	} catch (error) {
		handleError(error)
	} finally {
		cleaning.value = false
	}
}
</script>

<template>
	<div class="flex flex-col gap-4">
		<SettingsToggleCard
			:model-value="settings.keep_in_background"
			:title="formatMessage(messages.keepInBackgroundTitle)"
			:description="formatMessage(messages.keepInBackgroundDescription)"
			@update:model-value="updateSetting('keep_in_background', $event)"
		/>

		<SettingsToggleCard
			:model-value="false"
			:title="formatMessage(messages.cpuPriorityTitle)"
			:description="formatMessage(messages.cpuPriorityDescription)"
		>
			<template #footer>
				<div class="flex items-center gap-2">
					<select
						:value="settings.cpu_priority"
						class="rounded-xl border border-surface-4 bg-surface-2 px-3 py-2 text-sm text-contrast focus:outline-none focus:ring-2 focus:ring-brand"
						@change="updateSetting('cpu_priority', ($event.target as HTMLSelectElement).value as CpuPriority)"
					>
						<option value="normal">{{ formatMessage(messages.priorityNormal) }}</option>
						<option value="above_normal">{{ formatMessage(messages.priorityAboveNormal) }}</option>
						<option value="high">{{ formatMessage(messages.priorityHigh) }}</option>
						<option value="below_normal">{{ formatMessage(messages.priorityBelowNormal) }}</option>
					</select>
				</div>
			</template>
		</SettingsToggleCard>

		<SettingsToggleCard
			:model-value="settings.eco_mode"
			:title="formatMessage(messages.ecoModeTitle)"
			:description="formatMessage(messages.ecoModeDescription)"
			@update:model-value="updateSetting('eco_mode', $event)"
		/>

		<SettingsToggleCard
			:model-value="settings.smooth_java_memory"
			:title="formatMessage(messages.smoothJavaMemoryTitle)"
			:description="formatMessage(messages.smoothJavaMemoryDescription)"
			@update:model-value="updateSetting('smooth_java_memory', $event)"
		/>

		<SettingsToggleCard
			:model-value="false"
			:title="formatMessage(messages.cleanCacheTitle)"
			:description="formatMessage(messages.cleanCacheDescription)"
		>
			<template #footer>
				<Button :disabled="cleaning" @click="cleanNow">
					{{ formatMessage(messages.cleanCacheButton) }}
				</Button>
			</template>
		</SettingsToggleCard>
	</div>
</template>
