<template>
	<div class="flex flex-col gap-4">
		<template v-if="profile">
			<section class="universal-card flex flex-col gap-4 !p-6">
				<div class="flex flex-col gap-1">
					<h1 class="m-0 text-xl font-semibold text-contrast">
						{{ formatMessage(messages.title) }}
					</h1>
					<p class="m-0 text-sm text-secondary">{{ formatMessage(messages.subtitle) }}</p>
				</div>
				<form class="flex flex-col gap-2.5" @submit.prevent="saveNickname">
					<label for="kumo-settings-nickname" class="text-sm font-medium text-contrast">
						{{ formatMessage(messages.nicknameLabel) }}
					</label>
					<div class="flex items-center gap-2.5">
						<KumoHead :name="nickname" size="2.5rem" :alt="nickname" />
						<Input
							id="kumo-settings-nickname"
							v-model="nickname"
							type="text"
							autocomplete="nickname"
							:icon="UserIcon"
							:placeholder="formatMessage(messages.nicknamePlaceholder)"
							wrapper-class="w-full"
						/>
					</div>
					<p class="m-0 text-xs text-secondary">{{ formatMessage(messages.nicknameHint) }}</p>
					<p v-if="nicknameError" class="m-0 text-sm font-medium text-red" role="alert">
						{{ nicknameError }}
					</p>
					<p v-if="nicknameNotice" class="m-0 text-sm font-medium text-green" role="status">
						{{ nicknameNotice }}
					</p>
					<div>
						<Button
							type="colored"
							color="brand"
							native-type="submit"
							:loading="savingNickname"
							:disabled="nickname.trim() === profile.nickname"
						>
							{{ formatMessage(messages.saveButton) }}
						</Button>
					</div>
				</form>
			</section>

			<section class="universal-card flex flex-col gap-3 !p-6">
				<h2 class="m-0 text-lg font-semibold text-contrast">
					{{ formatMessage(messages.securityTitle) }}
				</h2>
				<p class="m-0 text-sm text-secondary">
					{{ formatMessage(messages.emailLabel) }}:
					<span class="text-contrast">{{ profile.email }}</span>
				</p>
				<p class="m-0 text-xs text-secondary">{{ formatMessage(messages.securityHint) }}</p>
				<p v-if="resetError" class="m-0 text-sm font-medium text-red" role="alert">
					{{ resetError }}
				</p>
				<p v-if="resetNotice" class="m-0 text-sm font-medium text-green" role="status">
					{{ resetNotice }}
				</p>
				<div>
					<Button :loading="sendingReset" @click="sendReset">
						<KeyIcon aria-hidden="true" />
						{{ formatMessage(messages.resetButton) }}
					</Button>
				</div>
			</section>

			<section class="universal-card flex flex-col gap-3 !p-6">
				<div class="flex flex-wrap gap-2">
					<ButtonLink to="/kumo/profile" class="!justify-center">
						<UserIcon aria-hidden="true" />
						{{ formatMessage(messages.profileButton) }}
					</ButtonLink>
					<Button type="colored" color="red" @click="signOut">
						<LogOutIcon aria-hidden="true" />
						{{ formatMessage(messages.signOutButton) }}
					</Button>
				</div>
			</section>
		</template>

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
import { KeyIcon, LoaderSpinnerIcon, LogOutIcon, UserIcon } from '@modrinth/assets'
import {
	Button,
	ButtonLink,
	defineMessages,
	injectNotificationManager,
	Input,
	useVIntl,
} from '@modrinth/ui'
import { ref, watch } from 'vue'

import KumoHead from '@/components/ui/kumo/KumoHead.vue'
import { isValidKumoNickname, kumoCallbackUrl, useKumoSession } from '@/composables/kumo-auth.ts'

const { formatMessage } = useVIntl()
const { addNotification } = injectNotificationManager()
const { profile, ready, supabase, configured } = useKumoSession()

const nickname = ref(profile.value?.nickname ?? '')
const nicknameError = ref('')
const nicknameNotice = ref('')
const savingNickname = ref(false)
const sendingReset = ref(false)
const resetError = ref('')
const resetNotice = ref('')

const messages = defineMessages({
	title: { id: 'kumo.settings.title', defaultMessage: 'Налаштування акаунта' },
	subtitle: {
		id: 'kumo.settings.subtitle',
		defaultMessage: 'Керуйте нікнеймом, email і паролем вашого Kumo ID.',
	},
	nicknameLabel: { id: 'auth.kumo.nickname-label', defaultMessage: 'Нікнейм Minecraft' },
	nicknamePlaceholder: {
		id: 'auth.kumo.nickname-placeholder',
		defaultMessage: 'Наприклад, EveryMold267762',
	},
	nicknameHint: {
		id: 'kumo.settings.nickname-hint',
		defaultMessage: 'Нікнейм використовується для голови скіна та входу за нікнеймом.',
	},
	saveButton: { id: 'kumo.settings.save-button', defaultMessage: 'Зберегти нікнейм' },
	securityTitle: { id: 'kumo.settings.security-title', defaultMessage: 'Email і пароль' },
	emailLabel: { id: 'auth.kumo.email-label', defaultMessage: 'Email' },
	securityHint: {
		id: 'kumo.settings.security-hint',
		defaultMessage:
			'Ми надішлемо лист із посиланням для встановлення нового пароля. Посилання веде лише на сайт Kumo.',
	},
	resetButton: { id: 'kumo.settings.reset-button', defaultMessage: 'Змінити пароль' },
	profileButton: { id: 'kumo.settings.profile-button', defaultMessage: 'Мій профіль Kumo' },
	signOutButton: { id: 'kumo.settings.sign-out', defaultMessage: 'Вийти' },
	loading: { id: 'kumo.settings.loading', defaultMessage: 'Завантажуємо налаштування…' },
	nicknameSaved: { id: 'kumo.settings.nickname-saved', defaultMessage: 'Нікнейм оновлено' },
	nicknameTaken: {
		id: 'auth.kumo.error-taken',
		defaultMessage: 'Цей нікнейм уже зайнятий',
	},
	invalidNickname: {
		id: 'auth.kumo.invalid-nickname',
		defaultMessage: 'Нікнейм: 3–16 символів, лише латиниця, цифри та _',
	},
	nicknameUnavailable: {
		id: 'auth.kumo.error-nickname-login',
		defaultMessage: 'Вхід за нікнеймом недоступний. Увійдіть через email.',
	},
	resetSent: {
		id: 'kumo.settings.reset-sent',
		defaultMessage: 'Лист для зміни пароля надіслано на {email}',
	},
	resetFailed: {
		id: 'kumo.settings.reset-failed',
		defaultMessage: 'Не вдалося надіслати лист. Спробуйте пізніше.',
	},
	signedOut: { id: 'layout.kumo.signed-out', defaultMessage: 'Ви вийшли з Kumo ID' },
	notConfigured: {
		id: 'auth.kumo.not-configured',
		defaultMessage:
			'Акаунти Kumo ще не підключені. Додайте NUXT_PUBLIC_SUPABASE_URL і NUXT_PUBLIC_SUPABASE_ANON_KEY у Vercel.',
	},
})

watch(
	profile,
	(next) => {
		if (next) {
			nickname.value = next.nickname
		}
	},
	{ immediate: true },
)

watch(
	[ready, profile],
	() => {
		if (configured && ready.value && !profile.value) {
			void navigateTo('/auth/sign-in?redirect=/kumo/settings')
		}
	},
	{ immediate: true },
)

async function saveNickname() {
	nicknameError.value = ''
	nicknameNotice.value = ''
	const next = nickname.value.trim()
	if (!isValidKumoNickname(next)) {
		nicknameError.value = formatMessage(messages.invalidNickname)
		return
	}
	if (!supabase) {
		nicknameError.value = formatMessage(messages.notConfigured)
		return
	}
	savingNickname.value = true
	try {
		const { error } = await supabase.from('profiles').upsert(
			{
				id: profile.value?.id,
				username: next,
				minecraft_username: next,
				avatar_url: profile.value?.avatarUrl ?? null,
			},
			{ onConflict: 'id' },
		)
		if (error) {
			if (error.code === '23505' || /duplicate key/i.test(error.message)) {
				nicknameError.value = formatMessage(messages.nicknameTaken)
			} else if (
				error.code === 'PGRST205' ||
				error.code === '42P01' ||
				error.code === 'PGRST202' ||
				error.status === 404
			) {
				nicknameError.value = formatMessage(messages.nicknameUnavailable)
			} else {
				nicknameError.value = error.message
			}
			return
		}
		await supabase.auth.updateUser({ data: { nickname: next, minecraft_name: next } })
		nicknameNotice.value = formatMessage(messages.nicknameSaved)
	} finally {
		savingNickname.value = false
	}
}

async function sendReset() {
	resetError.value = ''
	resetNotice.value = ''
	if (!supabase || !profile.value?.email) {
		resetError.value = formatMessage(messages.resetFailed)
		return
	}
	sendingReset.value = true
	try {
		const { error } = await supabase.auth.resetPasswordForEmail(profile.value.email, {
			redirectTo: kumoCallbackUrl(),
		})
		if (error) {
			resetError.value = error.message || formatMessage(messages.resetFailed)
			return
		}
		resetNotice.value = formatMessage(messages.resetSent, { email: profile.value.email })
	} finally {
		sendingReset.value = false
	}
}

async function signOut() {
	await supabase?.auth.signOut()
	addNotification({ type: 'info', title: formatMessage(messages.signedOut) })
	await navigateTo('/')
}
</script>
