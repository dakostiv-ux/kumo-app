<template>
	<AuthCard>
		<div class="flex flex-col items-center gap-3 text-center">
			<KumoIcon style="font-size: 3rem" aria-hidden="true" />
			<div class="flex flex-col gap-1">
				<h1 class="m-0 text-2xl font-semibold text-contrast">
					{{ formatMessage(mode === 'sign-up' ? messages.signUpTitle : messages.title) }}
				</h1>
				<p class="m-0 text-sm text-secondary">{{ formatMessage(messages.subtitle) }}</p>
			</div>
		</div>

		<form class="flex flex-col gap-2.5" @submit.prevent="submit">
			<label for="kumo-nickname" class="text-sm font-medium text-contrast">
				{{ formatMessage(messages.nicknameLabel) }}
			</label>
			<div class="flex items-center gap-2.5">
				<KumoHead :name="trimmedName" size="2.5rem" :alt="trimmedName" />
				<Input
					id="kumo-nickname"
					v-model="name"
					type="text"
					autocomplete="username"
					:placeholder="formatMessage(messages.nicknamePlaceholder)"
					wrapper-class="w-full"
					autofocus
				/>
			</div>
			<p v-if="error" class="m-0 text-sm font-medium text-red" role="alert">{{ error }}</p>
			<Button
				type="colored"
				color="brand"
				class="!w-full !justify-center"
				native-type="submit"
				:disabled="!canSubmit"
			>
				{{ formatMessage(mode === 'sign-up' ? messages.signUpButton : messages.signInButton) }}
			</Button>
		</form>

		<div class="flex flex-col items-center gap-2 text-center text-sm">
			<button type="button" class="text-link" @click="toggleMode">
				{{ formatMessage(mode === 'sign-up' ? messages.switchToSignIn : messages.switchToSignUp) }}
			</button>
			<p class="m-0 text-xs text-secondary">{{ formatMessage(messages.privacy) }}</p>
		</div>
	</AuthCard>
</template>

<script setup lang="ts">
import { Button, defineMessages, injectNotificationManager, Input, useVIntl } from '@modrinth/ui'
import { computed, ref } from 'vue'

import AuthCard from '@/components/ui/auth/AuthCard.vue'
import KumoHead from '@/components/ui/kumo/KumoHead.vue'
import {
	closeAuthModal,
	finishAuth,
	isAuthEmbedded,
	useAuthRoute,
} from '@/composables/auth-modal.ts'
import { useKumoAccount } from '@/composables/kumo-account.ts'
import KumoIcon from '~/components/brand/KumoIcon.vue'

const props = withDefaults(defineProps<{ mode?: 'sign-in' | 'sign-up' }>(), { mode: 'sign-in' })

const { formatMessage } = useVIntl()
const { addNotification } = injectNotificationManager()
const authRoute = useAuthRoute()
const account = useKumoAccount()

const mode = ref(props.mode)
const name = ref(account.account.value?.name ?? '')
const error = ref('')

const trimmedName = computed(() => name.value.trim())
const canSubmit = computed(() => trimmedName.value.length > 0)

const messages = defineMessages({
	title: { id: 'auth.kumo.title', defaultMessage: 'Вхід до Kumo app' },
	signUpTitle: { id: 'auth.kumo.signup-title', defaultMessage: 'Створення Kumo ID' },
	subtitle: {
		id: 'auth.kumo.subtitle',
		defaultMessage: 'Без паролів і зовнішніх сайтів — достатньо вашого нікнейму Minecraft.',
	},
	nicknameLabel: { id: 'auth.kumo.nickname-label', defaultMessage: 'Нікнейм Minecraft' },
	nicknamePlaceholder: {
		id: 'auth.kumo.nickname-placeholder',
		defaultMessage: 'Наприклад, EveryMold267762',
	},
	signInButton: { id: 'auth.kumo.sign-in-button', defaultMessage: 'Увійти' },
	signUpButton: { id: 'auth.kumo.sign-up-button', defaultMessage: 'Створити Kumo ID' },
	switchToSignUp: {
		id: 'auth.kumo.switch-sign-up',
		defaultMessage: 'Немає Kumo ID? Створити новий',
	},
	switchToSignIn: {
		id: 'auth.kumo.switch-sign-in',
		defaultMessage: 'Вже маєте Kumo ID? Увійти',
	},
	invalid: {
		id: 'auth.kumo.invalid',
		defaultMessage: 'Введіть коректний нікнейм: 3–16 символів, латиниця, цифри або _',
	},
	welcomeBack: {
		id: 'auth.kumo.welcome-back',
		defaultMessage: 'З поверненням, {name}!',
	},
	created: {
		id: 'auth.kumo.created',
		defaultMessage: 'Kumo ID {name} створено',
	},
	privacy: {
		id: 'auth.kumo.privacy',
		defaultMessage: 'Профіль зберігається лише у вашому браузері.',
	},
})

function safeRedirect(raw: string | null | undefined): string | null {
	if (!raw) {
		return null
	}
	let value = raw
	try {
		value = decodeURIComponent(raw)
	} catch {
		// keep the raw value
	}
	if (!value.startsWith('/') || value.startsWith('//') || value.startsWith('/\\')) {
		return null
	}
	return value
}

function toggleMode() {
	mode.value = mode.value === 'sign-up' ? 'sign-in' : 'sign-up'
	error.value = ''
}

async function submit() {
	if (!canSubmit.value) {
		return
	}
	const trimmed = trimmedName.value
	if (!/^[A-Za-z0-9_]{3,16}$/.test(trimmed)) {
		error.value = formatMessage(messages.invalid)
		return
	}
	const signedIn = account.signIn(trimmed)
	addNotification({
		type: 'info',
		title: formatMessage(mode.value === 'sign-up' ? messages.created : messages.welcomeBack, {
			name: signedIn.name,
		}),
	})

	const redirect = safeRedirect(authRoute.query.redirect as string | undefined)
	if (redirect) {
		await finishAuth(redirect, false)
	} else if (isAuthEmbedded()) {
		closeAuthModal()
	} else {
		await navigateTo('/')
	}
}
</script>
