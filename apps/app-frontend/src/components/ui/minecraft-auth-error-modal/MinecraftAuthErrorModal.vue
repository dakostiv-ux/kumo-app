<script setup lang="ts">
import {
	CheckIcon,
	DropdownIcon,
	LogInIcon,
	MessagesSquareIcon,
	TextSearchIcon,
	WrenchIcon,
} from '@modrinth/assets'
import {
	Admonition,
	Button,
	ButtonLink,
	Collapsible,
	defineMessages,
	NewModal,
	useVIntl,
} from '@modrinth/ui'
import { computed, ref } from 'vue'

import { handleSevereError } from '@/composables/use-error.js'
import { login as login_flow, set_default_user } from '@/helpers/auth.js'
import { openExternalUrl } from '@/platform/external-links'
import { useCopyAsPaste } from '@/shared/composables/use-copy-as-paste'

import { type MinecraftAuthError, minecraftAuthErrors } from './minecraft-auth-errors'

const { formatMessage } = useVIntl()

const messages = defineMessages({
	title: {
		id: 'app.minecraft-auth-error.title',
		defaultMessage: 'Sign in Failed',
	},
	admonition: {
		id: 'app.minecraft-auth-error.admonition',
		defaultMessage:
			"We couldn't sign you into your Microsoft account. This may be due to account restrictions or regional limitations.",
	},
	whatHappened: {
		id: 'app.minecraft-auth-error.what-happened',
		defaultMessage: 'What we think happened',
	},
	howToFix: {
		id: 'app.minecraft-auth-error.how-to-fix',
		defaultMessage: 'How to fix it',
	},
	unknownError: {
		id: 'app.minecraft-auth-error.unknown-error',
		defaultMessage: 'Unknown error',
	},
	unknownDescription: {
		id: 'app.minecraft-auth-error.unknown-description',
		defaultMessage:
			"We don't recognize this error and can't recommend specific steps to resolve it.",
	},
	unknownHelpIntro: {
		id: 'app.minecraft-auth-error.unknown-help-intro',
		defaultMessage: 'Try visiting',
	},
	unknownHelpLink: {
		id: 'app.minecraft-auth-error.unknown-help-link',
		defaultMessage: 'Minecraft Login',
	},
	unknownHelpOutro: {
		id: 'app.minecraft-auth-error.unknown-help-outro',
		defaultMessage:
			'and signing in, as it may prompt you with the necessary steps. You can also contact support and we can look into it further.',
	},
	contactSupport: {
		id: 'app.minecraft-auth-error.contact-support',
		defaultMessage: 'Contact support',
	},
	signInAgain: {
		id: 'app.minecraft-auth-error.sign-in-again',
		defaultMessage: 'Sign in again',
	},
	debugInformation: {
		id: 'app.minecraft-auth-error.debug-information',
		defaultMessage: 'Debug information',
	},
	copied: {
		id: 'app.minecraft-auth-error.copied',
		defaultMessage: 'Copied',
	},
	inspectDebug: {
		id: 'app.minecraft-auth-error.inspect-debug',
		defaultMessage: 'Inspect debug info',
	},
	noErrorMessage: {
		id: 'app.minecraft-auth-error.no-error-message',
		defaultMessage: 'No error message.',
	},
})

const modal = ref<InstanceType<typeof NewModal>>()
const rawError = ref<string>('')
const matchedError = ref<MinecraftAuthError | null>(null)
const matchedCode = ref<string | null>(null)
const debugCollapsed = ref(true)
const copied = ref(false)
const copying = ref(false)
const copyAsPaste = useCopyAsPaste()
const loadingSignIn = ref(false)

function show(errorVal: { message?: string; code?: string }) {
	rawError.value = errorVal?.message ?? String(errorVal)

	matchedError.value = (errorVal?.code && minecraftAuthErrors[errorVal.code]) || null
	matchedCode.value = matchedError.value ? (errorVal?.code ?? null) : null

	debugCollapsed.value = true
	modal.value?.show()
}

function hide() {
	modal.value?.hide()
}

defineExpose({
	show,
	hide,
})

async function signInAgain() {
	try {
		loadingSignIn.value = true
		const loggedIn = await login_flow()
		if (loggedIn) {
			await set_default_user(loggedIn.profile.id)
		}
		loadingSignIn.value = false
		modal.value?.hide()
	} catch (err) {
		loadingSignIn.value = false
		handleSevereError(err)
	}
}

const debugInfo = computed(() => rawError.value || formatMessage(messages.noErrorMessage))

function localizeErrorText(text: string, suffix: string) {
	if (!matchedCode.value) return text
	const id = `app.minecraft-auth-error.${matchedCode.value}.${suffix}`
	return formatMessage({ id, defaultMessage: text })
}

async function inspectDebugInfo(text: string) {
	copying.value = true
	try {
		const url = await copyAsPaste(text)
		if (url) await openExternalUrl(url)
	} finally {
		copying.value = false
	}
	copied.value = true
	setTimeout(() => {
		copied.value = false
	}, 3000)
}
</script>

<template>
	<NewModal ref="modal" :header="formatMessage(messages.title)" :max-width="'548px'">
		<div class="flex flex-col gap-6">
			<Admonition type="warning" :body="formatMessage(messages.admonition)"></Admonition>

			<!-- Matched error details -->
			<div class="bg-surface-2 rounded-2xl p-4 px-5 flex flex-col gap-3">
				<template v-if="matchedError">
					<div class="flex flex-col gap-1.5">
						<h3 class="text-base font-bold m-0">{{ formatMessage(messages.whatHappened) }}</h3>
						<p class="text-sm text-secondary m-0">
							{{ localizeErrorText(matchedError.whatHappened, 'what') }}
						</p>
					</div>

					<div class="flex flex-col gap-1.5">
						<h3 class="text-base font-bold m-0">{{ formatMessage(messages.howToFix) }}</h3>
						<ol class="list-none flex flex-col gap-2 m-0 pl-0">
							<li
								v-for="(step, index) in matchedError.stepsToFix"
								:key="index"
								class="flex items-baseline gap-2"
							>
								<span
									class="inline-flex items-center justify-center shrink-0 w-5 h-5 rounded-full bg-surface-4 border border-solid border-surface-5 text-xs font-medium"
								>
									{{ index + 1 }}
								</span>
								<!-- eslint-disable-next-line vue/no-v-html -->
								<span
									class="text-sm [&_a]:text-info [&_a]:font-medium [&_a]:underline"
									v-html="localizeErrorText(step, `step-${index + 1}`)"
								/>
							</li>
						</ol>
					</div>
				</template>
				<template v-else>
					<div class="flex flex-col gap-1.5">
						<h3 class="text-base font-bold m-0">{{ formatMessage(messages.unknownError) }}</h3>
						<p class="text-sm text-secondary m-0">
							{{ formatMessage(messages.unknownDescription) }}
						</p>
						<p class="text-sm text-secondary m-0">
							{{ formatMessage(messages.unknownHelpIntro) }}
							<a
								class="text-info font-medium underline hover:underline"
								href="https://www.minecraft.net/en-us/login"
								>{{ formatMessage(messages.unknownHelpLink) }}</a
							>
							{{ formatMessage(messages.unknownHelpOutro) }}
						</p>
					</div>
				</template>
			</div>

			<!-- Action buttons -->
			<div class="flex items-center gap-1">
				<ButtonLink href="https://support.modrinth.com" class="flex-1" @click="modal?.hide()">
					<MessagesSquareIcon /> {{ formatMessage(messages.contactSupport) }}
				</ButtonLink>
				<Button
					type="colored"
					color="brand"
					:disabled="loadingSignIn"
					class="flex-1"
					@click="signInAgain"
				>
					<LogInIcon /> {{ formatMessage(messages.signInAgain) }}
				</Button>
			</div>

			<div class="flex flex-col gap-2">
				<div class="w-full h-[1px] bg-surface-5"></div>

				<!-- Debug info -->
				<div class="overflow-clip">
					<button
						class="flex items-center justify-between w-full bg-transparent border-0 py-4 cursor-pointer"
						@click="debugCollapsed = !debugCollapsed"
					>
						<span class="flex items-center gap-2 text-contrast font-extrabold m-0">
							<WrenchIcon class="h-4 w-4" />
							{{ formatMessage(messages.debugInformation) }}
						</span>
						<DropdownIcon
							class="h-5 w-5 text-secondary transition-transform"
							:class="{ 'rotate-180': !debugCollapsed }"
						/>
					</button>
					<Collapsible :collapsed="debugCollapsed">
						<div class="p-3 bg-surface-2 rounded-2xl text-xs flex flex-col gap-3 max-w-full">
							<div
								class="m-0 p-0 rounded-none bg-transparent text-sm font-mono break-words overflow-auto"
							>
								{{ debugInfo }}
							</div>
							<Button
								type="outlined"
								size="xs"
								class="w-fit"
								:disabled="copied || copying"
								@click="inspectDebugInfo(debugInfo)"
							>
								<CheckIcon v-if="copied" />
								<TextSearchIcon v-else />
								{{ copied ? formatMessage(messages.copied) : formatMessage(messages.inspectDebug) }}
							</Button>
						</div>
					</Collapsible>
				</div>
			</div>
		</div>
	</NewModal>
</template>
