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

		<div v-if="!configured" class="rounded-xl bg-surface-4 p-3 text-sm text-secondary" role="alert">
			{{ formatMessage(messages.notConfigured) }}
		</div>

		<div class="flex flex-col gap-2">
			<Button
				class="!w-full !justify-center"
				:disabled="!configured || loading"
				@click="oauth('google')"
			>
				<svg class="h-5 w-5" viewBox="0 0 24 24" aria-hidden="true">
					<path
						fill="#4285F4"
						d="M23.49 12.27c0-.79-.07-1.54-.19-2.27H12v4.51h6.47a5.57 5.57 0 0 1-2.4 3.58v3h3.86c2.26-2.09 3.56-5.17 3.56-8.82Z"
					/>
					<path
						fill="#34A853"
						d="M12 24c3.24 0 5.95-1.08 7.93-2.91l-3.86-3c-1.08.72-2.45 1.16-4.07 1.16-3.13 0-5.78-2.11-6.73-4.96H1.29v3.09A11.99 11.99 0 0 0 12 24Z"
					/>
					<path
						fill="#FBBC05"
						d="M5.27 14.29a7.2 7.2 0 0 1 0-4.58V6.62H1.29a11.99 11.99 0 0 0 0 10.76l3.98-3.09Z"
					/>
					<path
						fill="#EA4335"
						d="M12 4.75c1.77 0 3.35.61 4.6 1.8l3.42-3.42C17.95 1.19 15.24 0 12 0 7.31 0 3.26 2.69 1.29 6.62l3.98 3.09C6.22 6.86 8.87 4.75 12 4.75Z"
					/>
				</svg>
				{{ formatMessage(messages.oauthGoogle) }}
			</Button>
			<Button
				class="!w-full !justify-center"
				:disabled="!configured || loading"
				@click="oauth('github')"
			>
				<svg class="h-5 w-5" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true">
					<path
						d="M12 .5C5.65.5.5 5.65.5 12c0 5.09 3.29 9.4 7.86 10.93.58.11.79-.25.79-.56v-2.17c-3.2.7-3.87-1.37-3.87-1.37-.52-1.33-1.28-1.69-1.28-1.69-1.04-.71.08-.7.08-.7 1.15.08 1.76 1.18 1.76 1.18 1.02 1.75 2.68 1.24 3.34.95.1-.74.4-1.24.72-1.53-2.55-.29-5.24-1.28-5.24-5.68 0-1.26.45-2.28 1.18-3.09-.12-.29-.51-1.46.11-3.04 0 0 .96-.31 3.15 1.18a10.9 10.9 0 0 1 5.74 0c2.19-1.49 3.15-1.18 3.15-1.18.62 1.58.23 2.75.11 3.04.74.81 1.18 1.83 1.18 3.09 0 4.41-2.69 5.38-5.26 5.67.41.36.78 1.06.78 2.14v3.17c0 .31.21.68.8.56A11.51 11.51 0 0 0 23.5 12C23.5 5.65 18.35.5 12 .5Z"
					/>
				</svg>
				{{ formatMessage(messages.oauthGithub) }}
			</Button>
		</div>

		<div class="flex items-center gap-3 text-xs font-medium uppercase tracking-wide text-secondary">
			<span class="h-px flex-1 bg-surface-4" />
			{{ formatMessage(messages.or) }}
			<span class="h-px flex-1 bg-surface-4" />
		</div>

		<form v-if="mode === 'sign-in'" class="flex flex-col gap-2.5" @submit.prevent="submit">
			<label for="kumo-identifier" class="text-sm font-medium text-contrast">
				{{ formatMessage(messages.identifierLabel) }}
			</label>
			<Input
				id="kumo-identifier"
				v-model="identifier"
				type="text"
				autocomplete="username"
				:icon="UserIcon"
				:placeholder="formatMessage(messages.identifierPlaceholder)"
				wrapper-class="w-full"
			/>
			<label for="kumo-password" class="text-sm font-medium text-contrast">
				{{ formatMessage(messages.passwordLabel) }}
			</label>
			<Input
				id="kumo-password"
				v-model="password"
				type="password"
				autocomplete="current-password"
				:icon="KeyIcon"
				:placeholder="formatMessage(messages.passwordPlaceholder)"
				wrapper-class="w-full"
			/>
			<p v-if="error" class="m-0 text-sm font-medium text-red" role="alert">{{ error }}</p>
			<p v-if="notice" class="m-0 text-sm font-medium text-green" role="status">{{ notice }}</p>
			<Button
				type="colored"
				color="brand"
				class="!w-full !justify-center"
				native-type="submit"
				:loading="loading"
				:disabled="!configured"
			>
				{{ formatMessage(messages.signInButton) }}
			</Button>
		</form>

		<form v-else class="flex flex-col gap-2.5" @submit.prevent="submit">
			<label for="kumo-nickname" class="text-sm font-medium text-contrast">
				{{ formatMessage(messages.nicknameLabel) }}
			</label>
			<div class="flex items-center gap-2.5">
				<KumoHead :name="nickname" size="2.5rem" :alt="nickname" />
				<Input
					id="kumo-nickname"
					v-model="nickname"
					type="text"
					autocomplete="nickname"
					:icon="UserIcon"
					:placeholder="formatMessage(messages.nicknamePlaceholder)"
					wrapper-class="w-full"
				/>
			</div>
			<label for="kumo-email" class="text-sm font-medium text-contrast">
				{{ formatMessage(messages.emailLabel) }}
			</label>
			<Input
				id="kumo-email"
				v-model="email"
				type="email"
				autocomplete="email"
				:icon="MailIcon"
				:placeholder="formatMessage(messages.emailPlaceholder)"
				wrapper-class="w-full"
			/>
			<label for="kumo-new-password" class="text-sm font-medium text-contrast">
				{{ formatMessage(messages.passwordLabel) }}
			</label>
			<Input
				id="kumo-new-password"
				v-model="password"
				type="password"
				autocomplete="new-password"
				:icon="KeyIcon"
				:placeholder="formatMessage(messages.passwordPlaceholder)"
				wrapper-class="w-full"
			/>
			<label for="kumo-confirm-password" class="text-sm font-medium text-contrast">
				{{ formatMessage(messages.confirmLabel) }}
			</label>
			<Input
				id="kumo-confirm-password"
				v-model="confirmPassword"
				type="password"
				autocomplete="new-password"
				:icon="LockIcon"
				:placeholder="formatMessage(messages.confirmPlaceholder)"
				wrapper-class="w-full"
			/>
			<p v-if="error" class="m-0 text-sm font-medium text-red" role="alert">{{ error }}</p>
			<p v-if="notice" class="m-0 text-sm font-medium text-green" role="status">{{ notice }}</p>
			<Button
				type="colored"
				color="brand"
				class="!w-full !justify-center"
				native-type="submit"
				:loading="loading"
				:disabled="!configured"
			>
				{{ formatMessage(messages.signUpButton) }}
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
import { KeyIcon, LockIcon, MailIcon, UserIcon } from '@modrinth/assets'
import { Button, defineMessages, injectNotificationManager, Input, useVIntl } from '@modrinth/ui'
import { ref } from 'vue'

import AuthCard from '@/components/ui/auth/AuthCard.vue'
import KumoHead from '@/components/ui/kumo/KumoHead.vue'
import {
	closeAuthModal,
	finishAuth,
	isAuthEmbedded,
	useAuthRoute,
} from '@/composables/auth-modal.ts'
import {
	isValidKumoNickname,
	kumoAuthConfigured,
	kumoCallbackUrl,
	profileFromUser,
	useKumoSession,
} from '@/composables/kumo-auth.ts'
import KumoIcon from '~/components/brand/KumoIcon.vue'

const props = withDefaults(defineProps<{ mode?: 'sign-in' | 'sign-up' }>(), { mode: 'sign-in' })

const { formatMessage } = useVIntl()
const { addNotification } = injectNotificationManager()
const authRoute = useAuthRoute()
const { supabase } = useKumoSession()

const configured = kumoAuthConfigured()
const mode = ref(props.mode)
const identifier = ref('')
const nickname = ref('')
const email = ref('')
const password = ref('')
const confirmPassword = ref('')
const error = ref('')
const notice = ref('')
const loading = ref(false)

const emailPattern = /^[^\s@]+@[^\s@]+\.[^\s@]+$/

const messages = defineMessages({
	title: { id: 'auth.kumo.title', defaultMessage: 'Вхід до Kumo app' },
	signUpTitle: { id: 'auth.kumo.signup-title', defaultMessage: 'Створення Kumo ID' },
	subtitle: {
		id: 'auth.kumo.subtitle',
		defaultMessage: 'Захищений вхід на сайті Kumo — email, пароль і жодних зовнішніх сайтів.',
	},
	identifierLabel: { id: 'auth.kumo.identifier-label', defaultMessage: 'Email або нікнейм' },
	identifierPlaceholder: {
		id: 'auth.kumo.identifier-placeholder',
		defaultMessage: 'you@example.com або EveryMold267762',
	},
	nicknameLabel: { id: 'auth.kumo.nickname-label', defaultMessage: 'Нікнейм Minecraft' },
	nicknamePlaceholder: {
		id: 'auth.kumo.nickname-placeholder',
		defaultMessage: 'Наприклад, EveryMold267762',
	},
	emailLabel: { id: 'auth.kumo.email-label', defaultMessage: 'Email' },
	emailPlaceholder: { id: 'auth.kumo.email-placeholder', defaultMessage: 'you@example.com' },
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
	or: { id: 'auth.kumo.or', defaultMessage: 'або' },
	oauthGoogle: {
		id: 'auth.kumo.oauth-google',
		defaultMessage: 'Продовжити з Google',
	},
	oauthGithub: {
		id: 'auth.kumo.oauth-github',
		defaultMessage: 'Продовжити з GitHub',
	},
	invalidNickname: {
		id: 'auth.kumo.invalid-nickname',
		defaultMessage: 'Нікнейм: 3–16 символів, лише латиниця, цифри та _',
	},
	invalidEmail: { id: 'auth.kumo.invalid-email', defaultMessage: 'Введіть коректний email' },
	shortPassword: {
		id: 'auth.kumo.short-password',
		defaultMessage: 'Пароль має містити щонайменше 8 символів',
	},
	passwordMismatch: {
		id: 'auth.kumo.password-mismatch',
		defaultMessage: 'Паролі не збігаються',
	},
	privacy: {
		id: 'auth.kumo.privacy',
		defaultMessage:
			'Пароль зберігається у захищеному вигляді в Supabase. Ваші дані захищені та використовуються лише у Kumo app.',
	},
	welcomeBack: {
		id: 'auth.kumo.welcome-back',
		defaultMessage: 'З поверненням, {name}!',
	},
	created: {
		id: 'auth.kumo.created',
		defaultMessage: 'Kumo ID {name} створено',
	},
	confirmEmail: {
		id: 'auth.kumo.confirm-email',
		defaultMessage: 'Ми надіслали лист на {email}. Підтвердіть його, щоб увійти.',
	},
	notConfigured: {
		id: 'auth.kumo.not-configured',
		defaultMessage:
			'Акаунти Kumo ще не підключені. Додайте NUXT_PUBLIC_SUPABASE_URL і NUXT_PUBLIC_SUPABASE_ANON_KEY у Vercel.',
	},
	invalidCredentials: {
		id: 'auth.kumo.error-invalid',
		defaultMessage: 'Невірний email/нікнейм або пароль',
	},
	notConfirmed: {
		id: 'auth.kumo.error-not-confirmed',
		defaultMessage: 'Спершу підтвердіть email — лист уже у вашій пошті.',
	},
	userExists: {
		id: 'auth.kumo.error-user-exists',
		defaultMessage: 'Акаунт з таким email уже існує',
	},
	nicknameTaken: {
		id: 'auth.kumo.error-taken',
		defaultMessage: 'Цей нікнейм уже зайнятий',
	},
	providerDisabled: {
		id: 'auth.kumo.error-provider',
		defaultMessage: 'Цей спосіб входу ще не налаштований',
	},
	rateLimited: {
		id: 'auth.kumo.error-rate',
		defaultMessage: 'Забагато спроб. Спробуйте пізніше',
	},
	nicknameUnavailable: {
		id: 'auth.kumo.error-nickname-login',
		defaultMessage: 'Вхід за нікнеймом недоступний. Увійдіть через email.',
	},
	genericError: {
		id: 'auth.kumo.error-generic',
		defaultMessage: 'Не вдалося виконати дію. Спробуйте ще раз.',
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

function mapAuthError(cause: { message?: string; code?: string } | null | undefined): string {
	const text = cause?.message ?? ''
	if (/invalid login credentials/i.test(text)) {
		return formatMessage(messages.invalidCredentials)
	}
	if (/email not confirmed/i.test(text)) {
		return formatMessage(messages.notConfirmed)
	}
	if (/already registered|already exists/i.test(text)) {
		return formatMessage(messages.userExists)
	}
	if (/password should be at least|weak password/i.test(text)) {
		return formatMessage(messages.shortPassword)
	}
	if (/provider is not enabled|unsupported provider/i.test(text)) {
		return formatMessage(messages.providerDisabled)
	}
	if (/rate limit|too many requests|email rate/i.test(text)) {
		return formatMessage(messages.rateLimited)
	}
	if (/failed to fetch|networkerror|load failed|fetch failed/i.test(text)) {
		return formatMessage(messages.genericError)
	}
	if (/database error saving new user|duplicate key/i.test(text)) {
		return formatMessage(messages.nicknameTaken)
	}
	return text || formatMessage(messages.genericError)
}

function toggleMode() {
	mode.value = mode.value === 'sign-up' ? 'sign-in' : 'sign-up'
	error.value = ''
	notice.value = ''
}

async function afterAuth(user: Parameters<typeof profileFromUser>[0]) {
	const name = profileFromUser(user)?.nickname ?? ''
	const isNewAccount = mode.value === 'sign-up'
	addNotification({
		type: 'info',
		title: formatMessage(isNewAccount ? messages.created : messages.welcomeBack, { name }),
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

async function submit() {
	error.value = ''
	notice.value = ''
	if (!configured || !supabase) {
		error.value = formatMessage(messages.notConfigured)
		return
	}
	if (mode.value === 'sign-up') {
		await signUp()
		return
	}
	await signIn()
}

async function signIn() {
	const rawIdentifier = identifier.value.trim()
	if (!rawIdentifier) {
		error.value = formatMessage(messages.identifierLabel)
		return
	}
	if (!password.value) {
		error.value = formatMessage(messages.passwordLabel)
		return
	}

	loading.value = true
	try {
		let emailAddress = rawIdentifier
		if (!rawIdentifier.includes('@')) {
			const { data, error: lookupError } = await supabase!.rpc('kumo_resolve_login', {
				p_identifier: rawIdentifier,
				p_password: password.value,
			})
			if (lookupError) {
				error.value = formatMessage(
					lookupError.code === 'PGRST202' ? messages.nicknameUnavailable : messages.genericError,
				)
				return
			}
			emailAddress = typeof data === 'string' ? data : ''
			if (!emailAddress) {
				error.value = formatMessage(messages.invalidCredentials)
				return
			}
		}

		const { data, error: signInError } = await supabase!.auth.signInWithPassword({
			email: emailAddress,
			password: password.value,
		})
		if (signInError) {
			error.value = mapAuthError(signInError)
			return
		}
		await afterAuth(data.user)
	} finally {
		loading.value = false
	}
}

async function signUp() {
	const rawNickname = nickname.value.trim()
	if (!isValidKumoNickname(rawNickname)) {
		error.value = formatMessage(messages.invalidNickname)
		return
	}
	const emailAddress = email.value.trim()
	if (!emailPattern.test(emailAddress)) {
		error.value = formatMessage(messages.invalidEmail)
		return
	}
	if (password.value.length < 8) {
		error.value = formatMessage(messages.shortPassword)
		return
	}
	if (password.value !== confirmPassword.value) {
		error.value = formatMessage(messages.passwordMismatch)
		return
	}

	loading.value = true
	try {
		const { data: taken, error: takenError } = await supabase!.rpc('kumo_nickname_taken', {
			p_nickname: rawNickname,
		})
		if (!takenError && taken === true) {
			error.value = formatMessage(messages.nicknameTaken)
			return
		}

		const { data, error: signUpError } = await supabase!.auth.signUp({
			email: emailAddress,
			password: password.value,
			options: {
				data: { nickname: rawNickname, minecraft_name: rawNickname },
				emailRedirectTo: kumoCallbackUrl(),
			},
		})
		if (signUpError) {
			error.value = mapAuthError(signUpError)
			return
		}
		if (!data.session) {
			notice.value = formatMessage(messages.confirmEmail, { email: emailAddress })
			return
		}
		await afterAuth(data.user)
	} finally {
		loading.value = false
	}
}

async function oauth(provider: 'google' | 'github') {
	error.value = ''
	notice.value = ''
	if (!configured || !supabase) {
		error.value = formatMessage(messages.notConfigured)
		return
	}
	const { error: oauthError } = await supabase.auth.signInWithOAuth({
		provider,
		options: { redirectTo: kumoCallbackUrl() },
	})
	if (oauthError) {
		error.value = mapAuthError(oauthError)
	}
}
</script>
