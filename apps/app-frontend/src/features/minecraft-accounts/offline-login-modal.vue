<script setup lang="ts">
import { UserIcon } from '@modrinth/assets'
import {
	Button,
	commonMessages,
	defineMessages,
	injectNotificationManager,
	Input,
	useVIntl,
} from '@modrinth/ui'
import { ref } from 'vue'

import ModalWrapper from '@/components/ui/modal/ModalWrapper.vue'
import { login_offline } from '@/helpers/auth'

const { formatMessage } = useVIntl()
const { handleError } = injectNotificationManager()

const emit = defineEmits<{
	submit: [credentials: { profile: { id: string; name: string } }]
}>()

const modal = ref()
const username = ref('')
const loading = ref(false)

const usernamePattern = /^[A-Za-z0-9_]{3,16}$/

async function submit() {
	const name = username.value.trim()
	if (!usernamePattern.test(name) || loading.value) return

	loading.value = true
	const credentials = await login_offline(name).catch(handleError)
	loading.value = false

	if (credentials) {
		emit('submit', credentials)
		hide()
	}
}

function show() {
	username.value = ''
	modal.value.show()
}

function hide() {
	modal.value.hide()
}

defineExpose({ show, hide })

const messages = defineMessages({
	title: {
		id: 'minecraft-account.offline-login.title',
		defaultMessage: 'Play without a Microsoft account',
	},
	description: {
		id: 'minecraft-account.offline-login.description',
		defaultMessage:
			'Enter a nickname to play in offline mode. Offline accounts cannot join online-mode servers.',
	},
	username: {
		id: 'minecraft-account.offline-login.username',
		defaultMessage: 'Nickname',
	},
	placeholderUsername: {
		id: 'minecraft-account.offline-login.placeholder-username',
		defaultMessage: 'Steve',
	},
	playOffline: {
		id: 'minecraft-account.offline-login.play',
		defaultMessage: 'Play offline',
	},
})
</script>

<template>
	<ModalWrapper ref="modal">
		<template #title>
			<UserIcon />
			<span class="font-extrabold text-lg text-contrast">{{
				formatMessage(messages.title)
			}}</span>
		</template>
		<div class="w-[450px]">
			<p class="text-secondary m-0 mb-3">{{ formatMessage(messages.description) }}</p>
			<Input
				v-model="username"
				:placeholder="formatMessage(messages.placeholderUsername)"
				autocomplete="off"
				wrapper-class="w-full"
				@keydown.enter="submit"
			/>
		</div>
		<div class="flex gap-2 mt-4">
			<Button type="colored" color="brand" :disabled="loading" @click="submit">
				<UserIcon />
				{{ formatMessage(messages.playOffline) }}
			</Button>
			<Button @click="hide()">
				{{ formatMessage(commonMessages.cancelButton) }}
			</Button>
		</div>
	</ModalWrapper>
</template>
