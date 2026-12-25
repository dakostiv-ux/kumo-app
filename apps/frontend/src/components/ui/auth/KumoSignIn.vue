<template>
	<AuthCard>
		<div class="flex flex-col items-center gap-1 text-center">
			<h1 class="m-0 text-2xl font-semibold text-contrast">
				{{ formatMessage(mode === 'sign-up' ? messages.signUpTitle : messages.title) }}
			</h1>
		</div>

		<div v-if="!configured" class="rounded-xl bg-surface-4 p-3 text-sm text-secondary" role="alert">
			{{ formatMessage(messages.notConfigured) }}
		</div>

		<!-- 2x3 Grid of OAuth providers -->
		<div class="flex flex-col gap-2">
			<div class="grid grid-cols-2 gap-2">
				<Button
					v-for="provider in mainProviders"
					:key="provider.id"
					class="!w-full !justify-start gap-2.5 px-3"
					:disabled="!configured || loading"
					@click="oauth(provider.id)"
				>
					<component :is="provider.icon" class="h-5 w-5 shrink-0" />
					<span class="truncate">{{ provider.name }}</span>
				</Button>
			</div>

			<!-- Show More Button / Expanded Providers -->
			<div v-if="showMore" class="grid grid-cols-2 gap-2 pt-1">
				<Button
					v-for="provider in extendedProviders"
					:key="provider.id"
					class="!w-full !justify-start gap-2.5 px-3"
					:disabled="!configured || loading"
					@click="oauth(provider.id)"
				>
					<component :is="provider.icon" class="h-5 w-5 shrink-0" />
					<span class="truncate">{{ provider.name }}</span>
				</Button>
			</div>

			<Button
				v-if="!showMore"
				class="!w-full !justify-center text-sm"
				:disabled="!configured || loading"
				@click="showMore = true"
			>
				{{ formatMessage(messages.showMore) }}
			</Button>
		</div>

		<!-- Thin divider line without text -->
		<div class="h-px w-full bg-surface-4 my-1"></div>

		<!-- Sign In / Sign Up Form -->
		<form v-if="mode === 'sign-in'" class="flex flex-col gap-3" @submit.prevent="submit">
			<Input
				id="kumo-identifier"
				v-model="identifier"
				type="text"
				autocomplete="username"
				:icon="UserIcon"
				:placeholder="formatMessage(messages.identifierPlaceholder)"
				wrapper-class="w-full"
			/>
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

			<div class="flex items-center justify-center gap-2 text-sm text-secondary pt-1">
				<button type="button" class="text-link hover:underline bg-transparent border-0 cursor-pointer p-0 text-sm" @click="forgotPassword">
					{{ formatMessage(messages.forgotPassword) }}
				</button>
				<span>·</span>
				<button type="button" class="text-link hover:underline bg-transparent border-0 cursor-pointer p-0 text-sm" @click="toggleMode">
					{{ formatMessage(messages.switchToSignUp) }}
				</button>
			</div>
		</form>

		<form v-else class="flex flex-col gap-3" @submit.prevent="submit">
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
			<Input
				id="kumo-email"
				v-model="email"
				type="email"
				autocomplete="email"
				:icon="MailIcon"
				:placeholder="formatMessage(messages.emailPlaceholder)"
				wrapper-class="w-full"
			/>
			<Input
				id="kumo-new-password"
				v-model="password"
				type="password"
				autocomplete="new-password"
				:icon="KeyIcon"
				:placeholder="formatMessage(messages.passwordPlaceholder)"
				wrapper-class="w-full"
			/>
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

			<div class="flex items-center justify-center gap-2 text-sm text-secondary pt-1">
				<button type="button" class="text-link hover:underline bg-transparent border-0 cursor-pointer p-0 text-sm" @click="toggleMode">
					{{ formatMessage(messages.switchToSignIn) }}
				</button>
			</div>
		</form>
	</AuthCard>
</template>

<script setup lang="ts">
import {
	DiscordColorIcon,
	GitHubColorIcon,
	GoogleColorIcon,
	GitLabColorIcon,
	TwitchIcon,
	KeyIcon,
	LockIcon,
	MailIcon,
	UserIcon,
} from '@modrinth/assets'
import { Button, defineMessages, injectNotificationManager, Input, useVIntl } from '@modrinth/ui'
import { h, onMounted, ref } from 'vue'

import AuthCard from '@/components/ui/auth/AuthCard.vue'
import KumoHead from '@/components/ui/kumo/KumoHead.vue'
import {
	closeAuthModal,
	finishAuth,
	isAuthEmbedded,
	useAuthRoute,
} from '@/composables/auth-modal.ts'
import {
	clearKumoLauncherPort,
	isKumoLauncherQuery,
	isValidKumoNickname,
	kumoAuthConfigured,
	kumoCallbackUrl,
	kumoLauncherPortFromQuery,
	profileFromUser,
	redirectToKumoLauncher,
	rememberKumoLauncherPort,
	saveKumoProfile,
	storedKumoLauncherPort,
	useKumoSession,
} from '@/composables/kumo-auth.ts'

const props = withDefaults(defineProps<{ mode?: 'sign-in' | 'sign-up' }>(), { mode: 'sign-in' })

const { formatMessage } = useVIntl()
const { addNotification } = injectNotificationManager()
const authRoute = useAuthRoute()
const route = useRoute()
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
const showMore = ref(false)

const emailPattern = /^[^\s@]+@[^\s@]+\.[^\s@]+$/

onMounted(() => {
	if (isKumoLauncherQuery(authRoute.query) || isKumoLauncherQuery(route.query)) {
		rememberKumoLauncherPort(authRoute.query)
		rememberKumoLauncherPort(route.query)
	} else {
		clearKumoLauncherPort()
	}
})

const BitbucketIcon = {
	render: () => h('svg', { viewBox: '0 0 24 24', class: 'h-5 w-5 fill-current' }, [
		h('path', { d: 'M1.385 2h21.23a1.18 1.18 0 0 1 1.177 1.28L21.84 21.72a1.18 1.18 0 0 1-1.176 1.07H3.336a1.18 1.18 0 0 1-1.176-1.07L.208 3.28A1.18 1.18 0 0 1 1.385 2Zm14.28 12.5h-7.33l-1.33-5h9.99l-1.33 5Z' })
	])
}

const FacebookIcon = {
	render: () => h('svg', { viewBox: '0 0 24 24', class: 'h-5 w-5 fill-current' }, [
		h('path', { d: 'M24 12.073c0-6.627-5.373-12-12-12s-12 5.373-12 12c0 5.99 4.388 10.954 10.125 11.854v-8.385H7.078v-3.47h3.047V9.43c0-3.007 1.792-4.669 4.533-4.669 1.312 0 2.686.235 2.686.235v2.953H15.83c-1.491 0-1.956.925-1.956 1.874v2.25h3.328l-.532 3.47h-2.796v8.385C19.612 23.027 24 18.062 24 12.073Z' })
	])
}

const SpotifyIcon = {
	render: () => h('svg', { viewBox: '0 0 24 24', class: 'h-5 w-5 fill-current' }, [
		h('path', { d: 'M12 0C5.4 0 0 5.4 0 12s5.4 12 12 12 12-5.4 12-12S18.6 0 12 0Zm5.521 17.34c-.24.36-.72.48-1.08.24-2.94-1.8-6.6-2.22-10.92-1.22-.42.12-.84-.12-.96-.54-.12-.42.12-.84.54-.96 4.68-1.08 8.76-.6 12.12 1.56.36.24.48.72.24 1.08Zm1.56-3.48c-.3.48-.9.6-1.38.3-3.36-2.04-8.4-2.64-12.36-1.44-.54.18-1.14-.12-1.32-.66-.18-.54.12-1.14.66-1.32 4.56-1.38 10.2-72 13.98 1.56.48.3.6 0.9.3 1.38Zm.12-3.6c-4.02-2.38-10.68-2.6-14.52-1.44-.66.18-1.38-.18-1.56-.84-.18-.66.18-1.38.84-1.56 4.38-1.32 11.76-1.08 16.38 1.62.6.36.78 1.14.42 1.74-.36.6-1.14.78-1.56.48Z' })
	])
}

const SlackIcon = {
	render: () => h('svg', { viewBox: '0 0 24 24', class: 'h-5 w-5 fill-current' }, [
		h('path', { d: 'M5.042 15.165a2.528 2.528 0 0 1-2.522 2.523A2.528 2.528 0 0 1 0 15.165a2.527 2.527 0 0 1 2.52-2.52h2.522v2.52Zm1.261 0a2.528 2.528 0 0 1 2.521-2.52c1.392 0 2.521 1.129 2.521 2.52v6.313a2.528 2.528 0 0 1-2.521 2.522 2.528 2.528 0 0 1-2.521-2.522v-6.313Zm2.521-5.042a2.528 2.528 0 0 1-2.521-2.523A2.528 2.528 0 0 1 8.824 5.06a2.527 2.527 0 0 1 2.52 2.52v2.523H6.303Zm0-1.261a2.528 2.528 0 0 1 2.521-2.521c0-1.392 1.129-2.521 2.521-2.521h6.313a2.528 2.528 0 0 1 2.522 2.521 2.528 2.528 0 0 1-2.522 2.521h-6.313V8.862Zm5.042 3.782a2.528 2.528 0 0 1 2.522-2.521 2.528 2.528 0 0 1 2.522 2.521 2.528 2.528 0 0 1-2.522 2.522h-2.522v-2.522Zm-1.261 0a2.528 2.528 0 0 1-2.521 2.522c-1.392 0-2.521-1.13-2.521-2.522V6.303a2.528 2.528 0 0 1 2.521-2.521 2.528 2.528 0 0 1 2.521 2.521v6.314Zm-2.521 5.042a2.528 2.528 0 0 1 2.521 2.521 2.528 2.528 0 0 1-2.521 2.522 2.527 2.527 0 0 1-2.52-2.522v-2.521h2.52Zm0 1.261a2.528 2.528 0 0 1-2.521 2.521c0 1.392-1.129 2.521-2.521 2.521H2.52A2.528 2.528 0 0 1 0 20.207a2.528 2.528 0 0 1 2.52-2.521h6.313v2.521Z' })
	])
}

const NotionIcon = {
	render: () => h('svg', { viewBox: '0 0 24 24', class: 'h-5 w-5 fill-current' }, [
		h('path', { d: 'M4.456 3.447a1.056 1.056 0 0 0-.916.536l-3.08 5.62a1.056 1.056 0 0 0 .152 1.155l7.155 8.783a1.056 1.056 0 0 0 .822.39h6.326a1.056 1.056 0 0 0 .916-.536l3.08-5.62a1.056 1.056 0 0 0-.152-1.155l-7.155-8.783a1.056 1.056 0 0 0-.822-.39H4.456Z' })
	])
}

const FigmaIcon = {
	render: () => h('svg', { viewBox: '0 0 24 24', class: 'h-5 w-5 fill-current' }, [
		h('path', { d: 'M6 2h4a4 4 0 0 1 0 8H6V2Zm0 8h4a4 4 0 0 1 0 8H6v-8Zm0 8h4a4 4 0 1 1-4 4v-4ZM2 6a4 4 0 0 1 4-4h4v8H6a4 4 0 0 1-4-4Zm12-4h4a4 4 0 1 1 0 8h-4V2Z' })
	])
}

const LinkedinIcon = {
	render: () => h('svg', { viewBox: '0 0 24 24', class: 'h-5 w-5 fill-current' }, [
		h('path', { d: 'M19 3a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h14m-.5 15.5v-5.3a3.26 3.26 0 0 0-3.26-3.26c-.85 0-1.84.52-2.28 1.3v-1.11h-2.79v8.37h2.79v-4.93c0-.77.62-1.4 1.39-1.4a1.4 1.4 0 0 1 1.4 1.4v4.93h2.75M6.88 8.56a1.68 1.68 0 0 0 1.68-1.68c0-.93-.75-1.69-1.68-1.69a1.69 1.69 0 0 0-1.69 1.69c0 .93.76 1.68 1.69 1.68m1.39 9.94v-8.37H5.5v8.37h2.77Z' })
	])
}

const KakaoIcon = {
	render: () => h('svg', { viewBox: '0 0 24 24', class: 'h-5 w-5 fill-current' }, [
		h('path', { d: 'M12 3C6.48 3 2 6.58 2 11c0 2.84 1.83 5.33 4.59 6.74-.2.74-.74 2.68-.85 3.1-.13.49.18.48.38.35.16-.11 2.54-1.73 3.53-2.42.74.11 1.5.17 2.25.17 5.52 0 10-3.58 10-8s-4.48-8-10-8Z' })
	])
}

const ZoomIcon = {
	render: () => h('svg', { viewBox: '0 0 24 24', class: 'h-5 w-5 fill-current' }, [
		h('path', { d: 'M2 6a2 2 0 0 1 2-2h10a2 2 0 0 1 2 2v12a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V6Zm14 3.5 5-3.5v11l-5-3.5v-4Z' })
	])
}

const Web3Icon = {
	render: () => h('svg', { viewBox: '0 0 24 24', class: 'h-5 w-5 fill-current' }, [
		h('path', { d: 'M12 2L2 7l10 5 10-5-10-5zM2 17l10 5 10-5M2 12l10 5 10-5' })
	])
}

const mainProviders = [
	{ id: 'discord', name: 'Discord', icon: DiscordColorIcon },
	{ id: 'github', name: 'GitHub', icon: GitHubColorIcon },
	{ id: 'twitch', name: 'Twitch', icon: TwitchIcon },
	{ id: 'google', name: 'Google', icon: GoogleColorIcon },
	{ id: 'gitlab', name: 'GitLab', icon: GitLabColorIcon },
	{ id: 'bitbucket', name: 'Bitbucket', icon: BitbucketIcon },
] as const

const extendedProviders = [
	{ id: 'facebook', name: 'Facebook', icon: FacebookIcon },
	{ id: 'spotify', name: 'Spotify', icon: SpotifyIcon },
	{ id: 'slack', name: 'Slack', icon: SlackIcon },
	{ id: 'notion', name: 'Notion', icon: NotionIcon },
	{ id: 'figma', name: 'Figma', icon: FigmaIcon },
	{ id: 'linkedin', name: 'LinkedIn', icon: LinkedinIcon },
	{ id: 'kakao', name: 'Kakao', icon: KakaoIcon },
	{ id: 'zoom', name: 'Zoom', icon: ZoomIcon },
	{ id: 'web3', name: 'Web3 Wallet', icon: Web3Icon },
] as const

const messages = defineMessages({
	title: { id: 'auth.kumo.title', defaultMessage: 'Увійти до Kumo app' },
	signUpTitle: { id: 'auth.kumo.signup-title', defaultMessage: 'Створення Kumo ID' },
	identifierPlaceholder: {
		id: 'auth.kumo.identifier-placeholder',
		defaultMessage: 'Ел. пошта або ім\'я користувача',
	},
	passwordPlaceholder: {
		id: 'auth.kumo.password-placeholder',
		defaultMessage: 'Пароль',
	},
	nicknamePlaceholder: {
		id: 'auth.kumo.nickname-placeholder',
		defaultMessage: 'Нікнейм Minecraft',
	},
	emailPlaceholder: { id: 'auth.kumo.email-placeholder', defaultMessage: 'you@example.com' },
	confirmPlaceholder: {
		id: 'auth.kumo.confirm-placeholder',
		defaultMessage: 'Повторіть пароль',
	},
	signInButton: { id: 'auth.kumo.sign-in-button', defaultMessage: 'Увійти в акаунт →' },
	signUpButton: { id: 'auth.kumo.sign-up-button', defaultMessage: 'Створити Kumo ID' },
	showMore: { id: 'auth.kumo.show-more', defaultMessage: 'Показати більше' },
	forgotPassword: { id: 'auth.kumo.forgot-password', defaultMessage: 'Не пам\'ятаю пароль' },
	switchToSignUp: {
		id: 'auth.kumo.switch-sign-up',
		defaultMessage: 'Немає акаунта? Створити новий',
	},
	switchToSignIn: {
		id: 'auth.kumo.switch-sign-in',
		defaultMessage: 'Вже маєте акаунт? Увійти',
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
	resetSent: {
		id: 'auth.kumo.reset-sent',
		defaultMessage: 'Інструкції з відновлення пароля надіслано на вашу пошту.',
	},
	notConfigured: {
		id: 'auth.kumo.not-configured',
		defaultMessage: 'Акаунти Kumo ще не підключені.',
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
		defaultMessage: 'Цей спосіб входу ще не налаштований у Supabase.',
	},
	rateLimited: {
		id: 'auth.kumo.error-rate',
		defaultMessage: 'Забагато спроб. Спробуйте пізніше',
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
		// keep raw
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
	if (/provider is not enabled|unsupported provider|signups not allowed/i.test(text)) {
		return formatMessage(messages.providerDisabled)
	}
	if (/rate limit|too many requests|email rate/i.test(text)) {
		return formatMessage(messages.rateLimited)
	}
	return text || formatMessage(messages.genericError)
}

function toggleMode() {
	mode.value = mode.value === 'sign-up' ? 'sign-in' : 'sign-up'
	error.value = ''
	notice.value = ''
}

async function forgotPassword() {
	error.value = ''
	notice.value = ''
	const emailAddr = identifier.value.trim()
	if (!emailAddr || !emailPattern.test(emailAddr)) {
		error.value = 'Введіть вашу ел. пошту у поле вводу вище, щоб відновити пароль.'
		return
	}
	if (!configured || !supabase) {
		error.value = formatMessage(messages.notConfigured)
		return
	}
	loading.value = true
	try {
		const { error: resetError } = await supabase.auth.resetPasswordForEmail(emailAddr, {
			redirectTo: kumoCallbackUrl('/auth/callback?type=recovery'),
		})
		if (resetError) {
			error.value = mapAuthError(resetError)
			return
		}
		notice.value = formatMessage(messages.resetSent)
	} finally {
		loading.value = false
	}
}

async function afterAuth(user: Parameters<typeof profileFromUser>[0]) {
	await saveKumoProfile(supabase, user)

	const launcherQuery = isKumoLauncherQuery(authRoute.query) || isKumoLauncherQuery(route.query)
	const port =
		kumoLauncherPortFromQuery(authRoute.query) ??
		kumoLauncherPortFromQuery(route.query) ??
		(launcherQuery ? storedKumoLauncherPort() : null)
	if (port !== null && (await redirectToKumoLauncher(supabase, port))) {
		return
	}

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
		error.value = formatMessage(messages.identifierPlaceholder)
		return
	}
	if (!password.value) {
		error.value = formatMessage(messages.passwordPlaceholder)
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
			if (!lookupError && data) {
				emailAddress = String(data)
			} else {
				const { data: profileData } = await supabase!
					.from('profiles')
					.select('id')
					.or(`username.eq.${rawIdentifier},minecraft_username.eq.${rawIdentifier}`)
					.maybeSingle()
				if (profileData) {
					const { data: retryData } = await supabase!.rpc('kumo_resolve_login', {
						p_identifier: rawIdentifier,
						p_password: password.value,
					})
					if (retryData) emailAddress = String(retryData)
				}
			}
			if (!emailAddress || !emailAddress.includes('@')) {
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

async function oauth(providerId: string) {
	error.value = ''
	notice.value = ''
	if (!configured || !supabase) {
		error.value = formatMessage(messages.notConfigured)
		return
	}
	if (isKumoLauncherQuery(authRoute.query) || isKumoLauncherQuery(route.query)) {
		rememberKumoLauncherPort(authRoute.query)
		rememberKumoLauncherPort(route.query)
	} else {
		clearKumoLauncherPort()
	}
	loading.value = true
	try {
		const { error: oauthError } = await supabase.auth.signInWithOAuth({
			provider: providerId as any,
			options: { redirectTo: window.location.origin + '/auth/callback' },
		})
		if (oauthError) {
			error.value = mapAuthError(oauthError)
		}
	} catch (err: any) {
		error.value = mapAuthError(err)
	} finally {
		loading.value = false
	}
}
</script>
