<script setup lang="ts">
import {
	AppearanceSettingsLayout,
	defineMessages,
	injectAuth,
	injectNotificationManager,
	injectUserPreferences,
	provideAppearanceSettings,
	useVIntl,
} from '@modrinth/ui'
import { useMutation, useQueryClient } from '@tanstack/vue-query'
import { computed } from 'vue'

import SidebarModulesSettings from './sidebar-modules-settings.vue'

import { useAccentColor } from '@/composables/use-accent-color.ts'
import { useAppSettings } from '@/composables/use-app-settings.ts'
import {
	type ColorTheme,
	type DarkTheme,
	isPreferredDarkTheme,
	useTheme,
} from '@/composables/use-theme.ts'
import { type AppSettings, appSettingsKeys, get, set } from '@/helpers/settings.ts'

const theme = useTheme()
const appSettings = useAppSettings()
const { color: accentColor, presets: accentPresets, set: setAccentColor } = useAccentColor()
const { formatMessage } = useVIntl()
const auth = injectAuth()
const { handleError } = injectNotificationManager()
const { updatePreferences } = injectUserPreferences()
const queryClient = useQueryClient()

type AppearanceSettingKey = 'theme' | 'sync_theme_across_devices' | 'advanced_rendering'

type AppearanceSettings = Pick<AppSettings, AppearanceSettingKey>

function readAppearanceSettings(): AppearanceSettings {
	return {
		theme: theme.preferred,
		sync_theme_across_devices: theme.syncAcrossDevices,
		advanced_rendering: theme.advancedRendering,
	}
}

function applyAppearanceSettings(value: AppearanceSettings, preferredDark?: DarkTheme): void {
	if (preferredDark) {
		theme.preferredDark = preferredDark
	} else if (isPreferredDarkTheme(value.theme)) {
		theme.preferredDark = value.theme
	}
	theme.preferred = value.theme
	theme.syncAcrossDevices = value.sync_theme_across_devices
	theme.advancedRendering = value.advanced_rendering
}

const settingsMutation = useMutation({
	mutationKey: appSettingsKeys.update,
	scope: { id: 'app-settings' },
	networkMode: 'always',
	mutationFn: async (patch: Partial<AppearanceSettings>) => {
		await set({ ...(await get()), ...patch })
	},
	onMutate: async (patch) => {
		const previousAppearance = readAppearanceSettings()
		const previousPreferredDark = theme.preferredDark
		applyAppearanceSettings({ ...previousAppearance, ...patch })

		await queryClient.cancelQueries({ queryKey: appSettingsKeys.all })
		const previousSettings = queryClient.getQueryData<AppSettings>(appSettingsKeys.all)
		if (previousSettings) {
			queryClient.setQueryData(appSettingsKeys.all, { ...previousSettings, ...patch })
		}

		return { previousAppearance, previousPreferredDark, previousSettings }
	},
	onError: (error, _patch, context) => {
		if (context) {
			applyAppearanceSettings(context.previousAppearance, context.previousPreferredDark)
			if (context.previousSettings) {
				queryClient.setQueryData(appSettingsKeys.all, context.previousSettings)
			}
		}
		handleError(error)
	},
	onSettled: async () => {
		if (queryClient.isMutating({ mutationKey: appSettingsKeys.update }) === 1) {
			await queryClient.invalidateQueries({ queryKey: appSettingsKeys.all })
		}
	},
})

const themeOptions = computed(() =>
	theme.options.filter(
		(option) => option !== 'retro' || appSettings.devMode || theme.preferred === 'retro',
	),
)

const preferredDarkTheme = computed(() => theme.preferredDark)

function setTheme(value: ColorTheme): Promise<void> {
	if (theme.seasonalOverride && value !== theme.seasonalOverride) {
		theme.dismissSeasonalTheme()
	}
	return settingsMutation.mutateAsync({ theme: value })
}

function setSyncAcrossDevices(enabled: boolean): Promise<void> {
	return settingsMutation.mutateAsync({ sync_theme_across_devices: enabled })
}

function setAdvancedRendering(enabled: boolean): Promise<void> {
	return settingsMutation.mutateAsync({ advanced_rendering: enabled })
}

const messages = defineMessages({
	accentColorTitle: {
		id: 'app.settings.appearance.accent-color.title',
		defaultMessage: 'Accent color',
	},
	accentColorDescription: {
		id: 'app.settings.appearance.accent-color.description',
		defaultMessage:
			'Choose the accent color used for buttons, tabs, toggles and highlights throughout the app.',
	},
	accentColorCustom: {
		id: 'app.settings.appearance.accent-color.custom',
		defaultMessage: 'Custom color',
	},
})

provideAppearanceSettings({
	theme: {
		current: computed(() => theme.preferred),
		options: themeOptions,
		system: computed(() => (theme.native === 'light' ? 'light' : preferredDarkTheme.value)),
		preferredDark: preferredDarkTheme,
		set: setTheme,
		syncAcrossDevices: {
			value: computed(() => theme.syncAcrossDevices),
			set: setSyncAcrossDevices,
		},
		syncDisabled: computed(() => !auth.user.value),
	},
	advancedRendering: {
		value: computed(() => theme.advancedRendering),
		set: setAdvancedRendering,
	},
	updatePreferences,
})
</script>

<template>
	<AppearanceSettingsLayout />
	<section class="mt-8 border-0 border-t border-solid border-divider pt-6">
		<div class="flex flex-col gap-1">
			<h2 class="m-0 text-xl font-semibold text-contrast">
				{{ formatMessage(messages.accentColorTitle) }}
			</h2>
			<p class="m-0 text-secondary">
				{{ formatMessage(messages.accentColorDescription) }}
			</p>
		</div>
		<div class="mt-4 flex items-center gap-3">
			<button
				v-for="preset in accentPresets"
				:key="preset.id"
				type="button"
				:aria-label="preset.id"
				:aria-pressed="accentColor === preset.color"
				class="h-9 w-9 shrink-0 cursor-pointer rounded-full border border-solid border-button-border p-0"
				:class="
					accentColor === preset.color
						? 'ring-2 ring-brand ring-offset-2 ring-offset-bg'
						: 'hover:brightness-110'
				"
				:style="{ backgroundColor: preset.color }"
				@click="setAccentColor(preset.color)"
			/>
			<label
				v-tooltip="formatMessage(messages.accentColorCustom)"
				class="relative flex h-9 w-9 cursor-pointer items-center justify-center rounded-full border border-solid border-button-border"
				:class="
					accentPresets.some((preset) => preset.color === accentColor)
						? ''
						: 'ring-2 ring-brand ring-offset-2 ring-offset-bg'
				"
			>
				<input
					type="color"
					:value="accentColor"
					class="absolute inset-0 h-full w-full cursor-pointer opacity-0"
					@input="setAccentColor(($event.target as HTMLInputElement).value)"
				/>
				<span
					class="pointer-events-none h-5 w-5 rounded-full border border-solid border-button-border"
					:style="{ backgroundColor: accentColor }"
				/>
			</label>
		</div>
	</section>
	<SidebarModulesSettings />
</template>
