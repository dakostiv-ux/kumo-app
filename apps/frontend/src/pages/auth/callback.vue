<template>
	<AuthCard>
		<div class="flex flex-col items-center gap-3 text-center">
			<KumoIcon style="font-size: 3rem" aria-hidden="true" />
			<div class="flex flex-col gap-1">
				<h1 class="m-0 text-2xl font-semibold text-contrast">
					{{ formatMessage(recovery ? messages.recoveryTitle : messages.title) }}
				</h1>
				<p class="m-0 text-sm text-secondary">
					{{ formatMessage(recovery ? messages.recoverySubtitle : messages.subtitle) }}
				</p>
			</div>
		</div>

		<form v-if="recovery" class="flex flex-col gap-2.5" @submit.prevent="savePassword">
			<label for="kumo-callback-password" class="text-sm font-medium text-contrast">
				{{ formatMessage(messages.passwordLabel) }}
			</label>
			<Input
				id="kumo-callback-password"
				v-model="password"
				type="password"
				autocomplete="new-password"
				:icon="KeyIcon"
				:placeholder="formatMessage(messages.passwordPlaceholder)"
				wrapper-class="w-full"
			/>
			<label for="kumo-callback-confirm" class="text-sm font-medium text-contrast">
				{{ formatMessage(messages.confirmLabel) }}
			</label>
			<Input
				id="kumo-callback-confirm"
				v-model="confirmPassword"
				type="password"
				autocomplete="new-password"
				:icon="LockIcon"
				:placeholder="formatMessage(messages.confirmPlaceholder)"
				wrapper-class="w-full"
			/>
			<p v-if="error" class="m-0 text-sm font-medium text-red" role="alert">{{ error }}</p>
			<Button
				type="colored"
				color="brand"
				class="!w-full !justify-center"
				native-type="submit"
				:loading="saving"
			>
				{{ formatMessage(messages.saveButton) }}
			</Button>
		</form>

		<div v-else class="flex flex-col items-center gap-3 text-center">
			<template v-if="error">
				<p class="m-0 text-sm font-medium text-red" role="alert">{{ error }}</p>
			</template>
			<template v-else>
				<LoaderSpinnerIcon class="h-6 w-6 animate-spin text-secondary" aria-hidden="true" />
				<p class="m-0 text-sm text-secondary">{{ formatMessage(messages.wait) }}</p>
			</template>
			<NuxtLink to="/auth/sign-in" class="text-sm text-link">
				{{ formatMessage(messages.back) }}
			</NuxtLink>
		</div>
	</AuthCard>
</template>

<script setup lang="ts">
import { KeyIcon, LoaderSpinnerIcon, LockIcon } from '@modrinth/assets'
import { Button, defineMessages, injectNotificationManager, Input, useVIntl } from '@modrinth/ui'
import { onMounted, onUnmounted, ref } from 'vue'

import AuthCard from '@/components/ui/auth/AuthCard.vue'
import {
	kumoLauncherPortFromQuery,
	rememberKumoLauncherPort,
	redirectToKumoLauncher,
	saveKumoProfile,
	storedKumoLauncherPort,
	useKumoSession,
} from '@/composables/kumo-auth.ts'
import KumoIcon from '~/components/brand/KumoIcon.vue'

const { formatMessage } = useVIntl()
const { addNotification } = injectNotificationManager()
const { supabase } = useKumoSession()
const route = useRoute()

const recovery = ref(false)
const error = ref('')
const saving = ref(false)
const password = ref('')
const confirmPassword = ref('')

let fallbackTimer: ReturnType<typeof setTimeout> | undefined
let unsubscribe: (() => void) | undefined

const messages = defineMessages({
	title: { id: 'auth.callback.title', defaultMessage: 'Завершуємо вхід' },
	subtitle: {
		id: 'auth.callback.subtitle',
		defaultMessage: 'Перевіряємо ваш акаунт Kumo ID. Це займе лише мить.',
	},
	recoveryTitle: { id: 'auth.callback.recovery-title', defaultMessage: 'Новий пароль' },
	recoverySubtitle: {
		id: 'auth.callback.recovery-subtitle',
		defaultMessage: 'Придумайте новий пароль для вашого Kumo ID.',
	},
	passwordLabel: { id: 'auth.kumo.password-label', defaultMessage: 'Пароль' },
	passwordPlaceholder: {
		id: 'auth.kumo.password-placeholder',
		defaultMessage: 'Щонайменше 8 символів',
	},
	confirmLabel: { id: 'auth.kumo.confirm-label', defaultMessage: 'Підтвердіть пароль' },
	confirmPlaceholder: {
		id: 'auth.kumo.confirm-placeholder',
		defaultMessage: 'Повторіть пароль',
	},
	saveButton: { id: 'auth.callback.save-button', defaultMessage: 'Зберегти пароль' },
	wait: { id: 'auth.callback.wait', defaultMessage: 'Хвилинку…' },
	back: { id: 'auth.callback.back', defaultMessage: 'Повернутися до входу' },
	done: { id: 'auth.callback.done', defaultMessage: 'Вхід виконано. Ласкаво просимо!' },
	passwordSaved: {
		id: 'auth.callback.password-saved',
		defaultMessage: 'Пароль оновлено',
	},
	shortPassword: {
		id: 'auth.kumo.short-password',
		defaultMessage: 'Пароль має містити щонайменше 8 символів',
	},
	passwordMismatch: {
		id: 'auth.kumo.password-mismatch',
		defaultMessage: 'Паролі не збігаються',
	},
	failed: {
		id: 'auth.callback.failed',
		defaultMessage: 'Не вдалося завершити вхід. Поверніться та спробуйте ще раз.',
	},
	notConfigured: {
		id: 'auth.kumo.not-configured',
		defaultMessage:
			'Акаунти Kumo ще не підключені. Додайте NUXT_PUBLIC_SUPABASE_URL і NUXT_PUBLIC_SUPABASE_ANON_KEY у Vercel.',
	},
})

function hashParams(): URLSearchParams {
	return new URLSearchParams(window.location.hash.replace(/^#/, ''))
}

async function finish() {
	if (!supabase) {
		addNotification({ type: 'info', title: formatMessage(messages.done) })
		await navigateTo('/')
		return
	}
	const { data: sessionData } = await supabase.auth.getSession()
	const session = sessionData.session
	if (!session) {
		addNotification({ type: 'info', title: formatMessage(messages.done) })
		await navigateTo('/')
		return
	}
	await saveKumoProfile(supabase, session.user)
	const port = kumoLauncherPortFromQuery(route.query) ?? storedKumoLauncherPort()
	if (port !== null && (await redirectToKumoLauncher(supabase, port))) {
		return
	}
	addNotification({ type: 'info', title: formatMessage(messages.done) })
	await navigateTo('/')
}

async function savePassword() {
	error.value = ''
	if (password.value.length < 8) {
		error.value = formatMessage(messages.shortPassword)
		return
	}
	if (password.value !== confirmPassword.value) {
		error.value = formatMessage(messages.passwordMismatch)
		return
	}
	if (!supabase) {
		error.value = formatMessage(messages.notConfigured)
		return
	}
	saving.value = true
	try {
		const { error: updateError } = await supabase.auth.updateUser({ password: password.value })
		if (updateError) {
			error.value = updateError.message || formatMessage(messages.failed)
			return
		}
		addNotification({ type: 'info', title: formatMessage(messages.passwordSaved) })
		await navigateTo('/')
	} finally {
		saving.value = false
	}
}

onMounted(async () => {
	if (!supabase) {
		error.value = formatMessage(messages.notConfigured)
		return
	}
	rememberKumoLauncherPort(route.query)
	const params = hashParams()
	const description = params.get('error_description')
	if (description) {
		error.value = description
		return
	}
	recovery.value = params.get('type') === 'recovery' || route.query.type === 'recovery'

	const { data } = await supabase.auth.getSession()
	if (data.session) {
		if (!recovery.value) {
			finish()
		}
		return
	}

	const listener = supabase.auth.onAuthStateChange((event, session) => {
		if (!session) {
			return
		}
		if (event === 'PASSWORD_RECOVERY') {
			recovery.value = true
			return
		}
		finish()
	})
	unsubscribe = () => listener.data.subscription.unsubscribe()

	fallbackTimer = setTimeout(() => {
		if (!recovery.value) {
			error.value = formatMessage(messages.failed)
		}
	}, 2500)
})

onUnmounted(() => {
	if (fallbackTimer) {
		clearTimeout(fallbackTimer)
	}
	unsubscribe?.()
})
</script>
