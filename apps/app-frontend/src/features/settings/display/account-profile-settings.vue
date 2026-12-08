<script setup lang="ts">
import { Button, defineMessages, injectNotificationManager, useVIntl } from '@modrinth/ui'
import { useQueryClient } from '@tanstack/vue-query'
import { open, save } from '@tauri-apps/plugin-dialog'
import { ref } from 'vue'

import {
	accountProfileFilePath,
	currentAccountIdentity,
	exportCurrentAccountProfile,
	importAccountProfile,
} from '@/helpers/account-profile'
import { appSettingsKeys } from '@/helpers/settings'

const { formatMessage } = useVIntl()
const { addNotification, handleError } = injectNotificationManager()
const queryClient = useQueryClient()

const busy = ref(false)
const accountName = ref('')
const profilePath = ref('')

const messages = defineMessages({
	title: {
		id: 'app.account-profile-settings.title',
		defaultMessage: 'Account settings backup',
	},
	description: {
		id: 'app.account-profile-settings.description',
		defaultMessage:
			'Your theme, accent color, offline skins and launcher settings are saved automatically for the current account. Save them to a file to move them to another PC, or restore them from a backup.',
	},
	accountLabel: {
		id: 'app.account-profile-settings.account-label',
		defaultMessage: 'Account:',
	},
	fileLabel: {
		id: 'app.account-profile-settings.file-label',
		defaultMessage: 'Profile file:',
	},
	autoSaveNote: {
		id: 'app.account-profile-settings.auto-save-note',
		defaultMessage:
			'Changes are saved automatically to this file and to the launcher settings database.',
	},
	exportButton: {
		id: 'app.account-profile-settings.export-button',
		defaultMessage: 'Save settings to file',
	},
	importButton: {
		id: 'app.account-profile-settings.import-button',
		defaultMessage: 'Restore settings from file',
	},
	exportDialogTitle: {
		id: 'app.account-profile-settings.export-dialog-title',
		defaultMessage: 'Save account settings',
	},
	importDialogTitle: {
		id: 'app.account-profile-settings.import-dialog-title',
		defaultMessage: 'Select an account settings file',
	},
	exportSuccess: {
		id: 'app.account-profile-settings.export-success',
		defaultMessage: 'Account settings saved to file',
	},
	importSuccess: {
		id: 'app.account-profile-settings.import-success',
		defaultMessage: 'Account settings restored',
	},
})

function loadDetails(): void {
	void currentAccountIdentity().then((identity) => {
		accountName.value = identity.name
	})
	void accountProfileFilePath().then((path) => {
		profilePath.value = path ?? ''
	})
}

loadDetails()

async function exportProfile(): Promise<void> {
	if (busy.value) return
	busy.value = true
	try {
		const identity = await currentAccountIdentity()
		const safeName = identity.name.replace(/[^\w.-]+/g, '-').toLowerCase() || 'profile'
		const destination = await save({
			title: formatMessage(messages.exportDialogTitle),
			defaultPath: `kumo-account-settings-${safeName}.json`,
			filters: [{ name: 'JSON', extensions: ['json'] }],
		})
		if (!destination) return

		const written = await exportCurrentAccountProfile(destination)
		if (written) {
			addNotification({
				type: 'success',
				title: formatMessage(messages.exportSuccess),
			})
		}
	} catch (error) {
		handleError(error as Error)
	} finally {
		busy.value = false
	}
}

async function importProfile(): Promise<void> {
	if (busy.value) return
	busy.value = true
	try {
		const source = await open({
			title: formatMessage(messages.importDialogTitle),
			multiple: false,
			filters: [{ name: 'JSON', extensions: ['json'] }],
		})
		if (!source || Array.isArray(source)) return

		await importAccountProfile(source)
		await queryClient.invalidateQueries({ queryKey: appSettingsKeys.all })
		loadDetails()

		addNotification({
			type: 'success',
			title: formatMessage(messages.importSuccess),
		})
	} catch (error) {
		handleError(error as Error)
	} finally {
		busy.value = false
	}
}
</script>

<template>
	<section class="mt-8 border-0 border-t border-solid border-divider pt-6">
		<div class="flex flex-col gap-1">
			<h2 class="m-0 text-xl font-semibold text-contrast">
				{{ formatMessage(messages.title) }}
			</h2>
			<p class="m-0 text-secondary">
				{{ formatMessage(messages.description) }}
			</p>
		</div>

		<div
			class="mt-4 flex flex-col gap-4 rounded-2xl border border-solid border-divider bg-surface-2 p-4"
		>
			<div class="flex flex-col gap-1 text-sm">
				<span class="text-secondary">
					{{ formatMessage(messages.accountLabel) }}
					<span class="font-semibold text-contrast">{{ accountName }}</span>
				</span>
				<span v-if="profilePath" class="break-all text-secondary">
					{{ formatMessage(messages.fileLabel) }}
					<span class="font-mono text-xs text-contrast">{{ profilePath }}</span>
				</span>
			</div>

			<div class="flex flex-wrap gap-2">
				<Button :disabled="busy" @click="exportProfile">
					{{ formatMessage(messages.exportButton) }}
				</Button>
				<Button type="outlined" :disabled="busy" @click="importProfile">
					{{ formatMessage(messages.importButton) }}
				</Button>
			</div>

			<p class="m-0 text-xs text-secondary">
				{{ formatMessage(messages.autoSaveNote) }}
			</p>
		</div>
	</section>
</template>
