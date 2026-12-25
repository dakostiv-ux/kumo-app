<template>
	<div class="flex flex-col gap-4">
		<section v-if="profile" class="universal-card flex flex-col gap-5 !p-6">
			<div class="flex flex-wrap items-center gap-4">
				<KumoHead
					:name="profile.nickname"
					:src="profile.avatarUrl"
					size="5rem"
					:alt="profile.nickname"
				/>
				<div class="flex min-w-0 flex-col gap-1">
					<h1 class="m-0 truncate text-2xl font-semibold text-contrast">
						{{ profile.nickname }}
					</h1>
					<p class="m-0 truncate text-sm text-secondary">{{ profile.email }}</p>
				</div>
			</div>
			<div class="grid gap-3 sm:grid-cols-2">
				<div class="flex flex-col gap-1 rounded-xl bg-surface-4 p-3">
					<span class="text-xs font-medium uppercase tracking-wide text-secondary">
						{{ formatMessage(messages.idLabel) }}
					</span>
					<span class="truncate text-sm text-contrast">{{ profile.id }}</span>
				</div>
				<div class="flex flex-col gap-1 rounded-xl bg-surface-4 p-3">
					<span class="text-xs font-medium uppercase tracking-wide text-secondary">
						{{ formatMessage(messages.createdLabel) }}
					</span>
					<span class="truncate text-sm text-contrast">{{ createdLabel }}</span>
				</div>
			</div>
			<div class="flex flex-wrap gap-2">
				<ButtonLink to="/kumo/settings" class="!justify-center">
					<SettingsIcon aria-hidden="true" />
					{{ formatMessage(messages.settingsButton) }}
				</ButtonLink>
				<Button type="colored" color="red" @click="signOut">
					<LogOutIcon aria-hidden="true" />
					{{ formatMessage(messages.signOutButton) }}
				</Button>
			</div>
		</section>

		<section
			v-else-if="!configured"
			class="universal-card flex flex-col gap-2 !p-6 text-sm text-secondary"
		>
			{{ formatMessage(messages.notConfigured) }}
		</section>

		<section
			v-else
			class="universal-card flex items-center justify-center gap-3 !p-6 text-sm text-secondary"
		>
			<LoaderSpinnerIcon class="h-5 w-5 animate-spin" aria-hidden="true" />
			{{ formatMessage(messages.loading) }}
		</section>
	</div>
</template>

<script setup lang="ts">
import { LoaderSpinnerIcon, LogOutIcon, SettingsIcon } from '@modrinth/assets'
import {
	Button,
	ButtonLink,
	defineMessages,
	injectNotificationManager,
	useVIntl,
} from '@modrinth/ui'
import { computed, watch } from 'vue'

import KumoHead from '@/components/ui/kumo/KumoHead.vue'
import { useKumoSession } from '@/composables/kumo-auth.ts'

const { formatMessage } = useVIntl()
const { addNotification } = injectNotificationManager()
const { profile, ready, supabase, configured } = useKumoSession()

const messages = defineMessages({
	idLabel: { id: 'kumo.profile.id-label', defaultMessage: 'Kumo ID' },
	createdLabel: { id: 'kumo.profile.created-label', defaultMessage: 'Акаунт створено' },
	settingsButton: {
		id: 'kumo.profile.settings-button',
		defaultMessage: 'Налаштування акаунта',
	},
	signOutButton: { id: 'kumo.profile.sign-out', defaultMessage: 'Вийти' },
	loading: { id: 'kumo.profile.loading', defaultMessage: 'Завантажуємо профіль…' },
	signedOut: { id: 'layout.kumo.signed-out', defaultMessage: 'Ви вийшли з Kumo ID' },
	notConfigured: {
		id: 'auth.kumo.not-configured',
		defaultMessage:
			'Акаунти Kumo ще не підключені. Додайте NUXT_PUBLIC_SUPABASE_URL і NUXT_PUBLIC_SUPABASE_ANON_KEY у Vercel.',
	},
})

const createdLabel = computed(() => {
	if (!profile.value?.createdAt) {
		return '—'
	}
	return new Intl.DateTimeFormat(undefined, { dateStyle: 'long' }).format(
		new Date(profile.value.createdAt),
	)
})

watch(
	[ready, profile],
	() => {
		if (configured && ready.value && !profile.value) {
			void navigateTo('/auth/sign-in?redirect=/kumo/profile')
		}
	},
	{ immediate: true },
)

async function signOut() {
	await supabase?.auth.signOut()
	addNotification({ type: 'info', title: formatMessage(messages.signedOut) })
	await navigateTo('/')
}
</script>
