<script setup lang="ts">
import {
	CheckIcon,
	DownloadIcon,
	MessageIcon,
	SendIcon,
	ServerPlusIcon,
	SpinnerIcon,
	XIcon,
} from '@modrinth/assets'
import {
	Button,
	Combobox,
	type ComboboxOption,
	defineMessages,
	IconButton,
	injectNotificationManager,
	useVIntl,
} from '@modrinth/ui'
import { listen, type UnlistenFn } from '@tauri-apps/api/event'
import { computed, nextTick, onMounted, onUnmounted, ref, useTemplateRef } from 'vue'

import FriendHead from '@/components/ui/friends/FriendHead.vue'
import { currentAccountIdentity } from '@/helpers/account-profile'
import { toError } from '@/helpers/errors'
import {
	type BuildManifest,
	type CloudEntry,
	type CloudEvent,
	friends_apply_build,
	friends_apply_servers,
	friends_cloud_history,
	friends_cloud_send,
	friends_cloud_status,
	friends_cloud_sync_build,
	friends_cloud_sync_servers,
	type RadarFriend,
	type ServerSyncEntry,
} from '@/helpers/friends-local'
import { list } from '@/helpers/instance'

defineOptions({ name: 'FriendChatPanel' })

const props = defineProps<{ friend: RadarFriend }>()
const emit = defineEmits<{ close: []; changed: [] }>()

const { formatMessage } = useVIntl()
const { addNotification } = injectNotificationManager()

const messages = defineMessages({
	title: { id: 'app.friends-page.chat.title', defaultMessage: 'Chat & co-op' },
	close: { id: 'app.friends-page.chat.close', defaultMessage: 'Close' },
	offlineHint: {
		id: 'app.friends-page.chat.offline-hint',
		defaultMessage: 'Your friend will see the message as soon as they open Kumo app.',
	},
	connecting: {
		id: 'app.friends-page.chat.connecting',
		defaultMessage: 'Connecting to Kumo cloud…',
	},
	emptyHint: {
		id: 'app.friends-page.chat.empty-hint',
		defaultMessage: 'Write the first message — it is delivered instantly.',
	},
	chatPlaceholder: {
		id: 'app.friends-page.chat.placeholder',
		defaultMessage: 'Message your friend…',
	},
	send: { id: 'app.friends-page.chat.send', defaultMessage: 'Send' },
	buildLabel: { id: 'app.friends-page.chat.build-label', defaultMessage: 'Build to share' },
	latestBuild: {
		id: 'app.friends-page.chat.latest-build',
		defaultMessage: 'Most recent build',
	},
	syncBuild: { id: 'app.friends-page.chat.sync-build', defaultMessage: 'Sync build' },
	syncServers: { id: 'app.friends-page.chat.sync-servers', defaultMessage: 'Sync servers' },
	buildSent: {
		id: 'app.friends-page.chat.build-sent',
		defaultMessage: 'Build “{name}” sent',
	},
	serversSent: {
		id: 'app.friends-page.chat.servers-sent',
		defaultMessage: 'Sent {count} servers',
	},
	offerBuild: {
		id: 'app.friends-page.chat.offer-build',
		defaultMessage: '{from} offers a build',
	},
	offerBuildMeta: {
		id: 'app.friends-page.chat.offer-build-meta',
		defaultMessage: '{version} · {loader} · {count} mods',
	},
	offerServers: {
		id: 'app.friends-page.chat.offer-servers',
		defaultMessage: '{from} offers servers',
	},
	offerServersMeta: {
		id: 'app.friends-page.chat.offer-servers-meta',
		defaultMessage: '{count} servers to add to your list',
	},
	accept: { id: 'app.friends-page.chat.accept', defaultMessage: 'Accept' },
	decline: { id: 'app.friends-page.chat.decline', defaultMessage: 'Decline' },
	acceptServers: {
		id: 'app.friends-page.chat.accept-servers',
		defaultMessage: 'Add servers',
	},
	buildAccepted: {
		id: 'app.friends-page.chat.build-accepted',
		defaultMessage: 'Creating a copy of the build and downloading mods…',
	},
	serversAdded: {
		id: 'app.friends-page.chat.servers-added',
		defaultMessage: 'Server list updated',
	},
	actionFailed: {
		id: 'app.friends-page.action-failed',
		defaultMessage: 'Something went wrong',
	},
})

type ChatItem = {
	id: number
	entry: CloudEntry
	own: boolean
	handled: boolean
}

const meName = ref('')
const chat = ref<ChatItem[]>([])
const draft = ref('')
const sending = ref(false)
const busyAction = ref<'build' | 'servers' | null>(null)
const instances = ref<{ id: string; name: string }[]>([])
const instanceId = ref('')
const cloudConnected = ref(true)

const chatBox = useTemplateRef<HTMLDivElement>('chatBox')
const seen = new Set<string>()
let nextId = 1
let unlisten: UnlistenFn | undefined

const username = computed(() => meName.value || 'Kumo app')
const usernameLower = computed(() => username.value.trim().toLowerCase())

const instanceOptions = computed<ComboboxOption<string>[]>(() => [
	{ value: '', label: formatMessage(messages.latestBuild) },
	...instances.value.map((instance) => ({ value: instance.id, label: instance.name })),
])

function notifyError(title: string, error: unknown) {
	addNotification({ type: 'error', title, text: toError(error).message })
}

function notifyInfo(title: string, text?: string) {
	addNotification({ type: 'info', title, text })
}

function entryKey(entry: CloudEntry): string {
	if (entry.type === 'chat') return `chat:${entry.from}:${entry.at}:${entry.text}`
	if (entry.type === 'build-offer') {
		return `build:${entry.from}:${entry.manifest.name}:${entry.manifest.mods.length}`
	}
	return `servers:${entry.from}:${entry.servers.length}`
}

function toItem(entry: CloudEntry): ChatItem {
	return {
		id: nextId++,
		entry,
		own: entry.from.trim().toLowerCase() === usernameLower.value,
		handled: false,
	}
}

function appendEntry(entry: CloudEntry) {
	const key = entryKey(entry)
	if (seen.has(key)) return
	seen.add(key)
	chat.value.push(toItem(entry))
	void scrollChat()
}

function matchFriend(key: string) {
	return key === props.friend.name.trim().toLowerCase()
}

function handleEvent(event: { payload: CloudEvent }) {
	const payload = event.payload
	if (payload.kind === 'status') {
		cloudConnected.value = payload.connected
		return
	}
	if (payload.kind !== 'dm' || !matchFriend(payload.friend)) return
	appendEntry(payload.message)
}

async function scrollChat() {
	await nextTick()
	const box = chatBox.value
	if (box) box.scrollTop = box.scrollHeight
}

async function sendMessage() {
	const text = draft.value.trim()
	if (!text || sending.value) return
	draft.value = ''
	sending.value = true
	const item = toItem({ type: 'chat', from: username.value, text, at: Date.now() })
	chat.value.push(item)
	void scrollChat()
	try {
		await friends_cloud_send(props.friend.name, text)
	} catch (error) {
		chat.value = chat.value.filter((entry) => entry.id !== item.id)
		draft.value = text
		notifyError(formatMessage(messages.actionFailed), error)
	} finally {
		sending.value = false
	}
}

async function syncBuild() {
	if (busyAction.value) return
	busyAction.value = 'build'
	try {
		const manifest = await friends_cloud_sync_build(
			props.friend.name,
			instanceId.value || undefined,
		)
		const item = toItem({ type: 'build-offer', from: username.value, manifest })
		item.handled = true
		chat.value.push(item)
		void scrollChat()
		notifyInfo(formatMessage(messages.buildSent, { name: manifest.name }))
	} catch (error) {
		notifyError(formatMessage(messages.actionFailed), error)
	} finally {
		busyAction.value = null
	}
}

async function syncServers() {
	if (busyAction.value) return
	busyAction.value = 'servers'
	try {
		const count = await friends_cloud_sync_servers(props.friend.name)
		notifyInfo(formatMessage(messages.serversSent, { count }))
	} catch (error) {
		notifyError(formatMessage(messages.actionFailed), error)
	} finally {
		busyAction.value = null
	}
}

async function acceptBuild(item: ChatItem) {
	if (item.entry.type !== 'build-offer') return
	const manifest: BuildManifest = item.entry.manifest
	item.handled = true
	try {
		const message = await friends_apply_build(manifest)
		notifyInfo(formatMessage(messages.buildAccepted), message)
	} catch (error) {
		notifyError(formatMessage(messages.actionFailed), error)
	}
}

async function acceptServers(item: ChatItem) {
	if (item.entry.type !== 'servers-offer') return
	const servers: ServerSyncEntry[] = item.entry.servers
	item.handled = true
	try {
		await friends_apply_servers(servers)
		notifyInfo(formatMessage(messages.serversAdded))
		emit('changed')
	} catch (error) {
		notifyError(formatMessage(messages.actionFailed), error)
	}
}

async function loadInstances() {
	try {
		const all = await list()
		instances.value = all
			.map((instance) => ({ id: instance.id, name: instance.name }))
			.sort((a, b) => a.name.localeCompare(b.name))
	} catch {
		instances.value = []
	}
}

onMounted(async () => {
	unlisten = await listen<CloudEvent>('friends://cloud-event', handleEvent)
	try {
		meName.value = (await currentAccountIdentity()).name
	} catch {
		meName.value = 'Kumo app'
	}
	try {
		cloudConnected.value = (await friends_cloud_status()).connected
	} catch {
		cloudConnected.value = false
	}
	try {
		const history = await friends_cloud_history(props.friend.name)
		for (const entry of history) appendEntry(entry)
	} catch {
		chat.value = []
	}
	void scrollChat()
	void loadInstances()
})

onUnmounted(() => {
	if (unlisten) unlisten()
})
</script>

<template>
	<Teleport to="body">
		<div class="fixed inset-0 z-50 flex justify-end">
			<div class="absolute inset-0 bg-black/50 backdrop-blur-[2px]" @click="emit('close')" />
			<aside
				class="relative flex h-full w-full max-w-[460px] flex-col overflow-hidden border-l border-solid border-surface-4 bg-surface-2 shadow-2xl"
			>
				<header
					class="flex shrink-0 items-center gap-3 border-b border-solid border-surface-4 px-4 py-3"
				>
					<FriendHead :name="friend.name" size="md" />
					<div class="min-w-0 flex-1">
						<h2 class="m-0 truncate text-base font-bold text-contrast">{{ friend.name }}</h2>
						<p class="m-0 mt-0.5 flex items-center gap-2 text-xs text-secondary">
							<span
								class="inline-flex items-center gap-1"
								:class="friend.online ? 'text-green' : ''"
							>
								<span
									class="size-1.5 rounded-full"
									:class="friend.online ? 'bg-green' : 'bg-surface-5'"
								/>
								{{ friend.online ? 'В мережі' : 'Не в мережі' }}
							</span>
							<span class="truncate">· {{ formatMessage(messages.title) }}</span>
							<span v-if="!cloudConnected" class="truncate text-secondary">
								· {{ formatMessage(messages.connecting) }}
							</span>
						</p>
					</div>
					<IconButton
						type="quiet"
						size="md"
						:label="formatMessage(messages.close)"
						@click="emit('close')"
					>
						<XIcon class="size-5" />
					</IconButton>
				</header>

				<div class="flex min-h-0 flex-1 flex-col gap-3 px-4 py-3">
					<div
						v-if="!friend.online"
						class="shrink-0 rounded-xl border border-solid border-brand/30 bg-brand-highlight px-3 py-2 text-xs font-medium text-contrast"
					>
						{{ formatMessage(messages.offlineHint) }}
					</div>

					<div
						ref="chatBox"
						class="flex min-h-0 flex-1 flex-col gap-2 overflow-y-auto rounded-xl border border-solid border-surface-4 bg-surface-1 p-3"
					>
						<div
							v-if="chat.length === 0"
							class="flex flex-1 flex-col items-center justify-center gap-2 text-center"
						>
							<MessageIcon class="size-6 text-secondary" />
							<p class="m-0 max-w-[260px] text-xs text-secondary">
								{{ formatMessage(messages.emptyHint) }}
							</p>
						</div>

						<template v-for="item in chat" :key="item.id">
							<div
								v-if="item.entry.type === 'chat'"
								class="flex flex-col"
								:class="item.own ? 'items-end' : 'items-start'"
							>
								<span class="mb-0.5 text-[10px] font-semibold text-secondary">
									{{ item.own ? username : item.entry.from }}
								</span>
								<span
									class="max-w-[85%] break-words rounded-xl px-3 py-1.5 text-sm"
									:class="item.own ? 'bg-brand text-white' : 'bg-surface-3 text-contrast'"
								>
									{{ item.entry.text }}
								</span>
							</div>

							<div
								v-else
								class="w-full rounded-xl border border-solid border-brand/40 bg-surface-3 p-3"
							>
								<div class="flex items-start gap-2">
									<DownloadIcon
										v-if="item.entry.type === 'build-offer'"
										class="mt-0.5 size-4 shrink-0 text-brand"
									/>
									<ServerPlusIcon v-else class="mt-0.5 size-4 shrink-0 text-brand" />
									<div class="min-w-0 flex-1">
										<p class="m-0 text-sm font-semibold text-contrast">
											<template v-if="item.entry.type === 'build-offer'">
												{{
													formatMessage(messages.offerBuild, {
														from: item.own ? username : item.entry.from,
													})
												}}
											</template>
											<template v-else>
												{{
													formatMessage(messages.offerServers, {
														from: item.own ? username : item.entry.from,
													})
												}}
											</template>
										</p>
										<p
											v-if="item.entry.type === 'build-offer'"
											class="m-0 mt-0.5 text-xs text-secondary"
										>
											{{ item.entry.manifest.name }} ·
											{{
												formatMessage(messages.offerBuildMeta, {
													version: item.entry.manifest.gameVersion,
													loader: item.entry.manifest.loader,
													count: item.entry.manifest.mods.length,
												})
											}}
										</p>
										<p v-else class="m-0 mt-0.5 text-xs text-secondary">
											{{
												formatMessage(messages.offerServersMeta, {
													count: item.entry.servers.length,
												})
											}}
										</p>
									</div>
								</div>
								<div
									v-if="item.entry.type === 'build-offer' && !item.own && !item.handled"
									class="mt-2 flex items-center gap-2"
								>
									<Button type="colored" color="brand" size="sm" @click="acceptBuild(item)">
										<CheckIcon class="size-4" />
										{{ formatMessage(messages.accept) }}
									</Button>
									<Button type="quiet" size="sm" @click="item.handled = true">
										{{ formatMessage(messages.decline) }}
									</Button>
								</div>
								<div
									v-else-if="item.entry.type === 'servers-offer' && !item.own && !item.handled"
									class="mt-2 flex items-center gap-2"
								>
									<Button type="colored" color="brand" size="sm" @click="acceptServers(item)">
										<CheckIcon class="size-4" />
										{{ formatMessage(messages.acceptServers) }}
									</Button>
									<Button type="quiet" size="sm" @click="item.handled = true">
										{{ formatMessage(messages.decline) }}
									</Button>
								</div>
							</div>
						</template>
					</div>
				</div>

				<footer class="shrink-0 border-t border-solid border-surface-4 bg-surface-2 px-4 pb-4 pt-3">
					<div class="flex min-w-0 items-center gap-2">
						<Combobox
							v-model="instanceId"
							class="min-w-0 flex-1"
							:options="instanceOptions"
							:show-icon-in-selected="false"
							:placeholder="formatMessage(messages.buildLabel)"
						/>
						<Button
							type="outlined"
							color="brand"
							size="sm"
							class="shrink-0 whitespace-nowrap"
							:disabled="busyAction !== null"
							@click="syncBuild"
						>
							<SpinnerIcon v-if="busyAction === 'build'" class="size-4 animate-spin" />
							<DownloadIcon v-else class="size-4" />
							{{ formatMessage(messages.syncBuild) }}
						</Button>
					</div>
					<Button
						type="outlined"
						color="brand"
						size="sm"
						class="mt-2 w-full"
						:disabled="busyAction !== null"
						@click="syncServers"
					>
						<SpinnerIcon v-if="busyAction === 'servers'" class="size-4 animate-spin" />
						<ServerPlusIcon v-else class="size-4" />
						{{ formatMessage(messages.syncServers) }}
					</Button>
					<div class="mt-2 flex min-w-0 items-center gap-2">
						<input
							v-model="draft"
							type="text"
							class="h-10 min-w-0 flex-1 rounded-xl border border-solid border-surface-4 bg-surface-1 px-3 text-sm text-contrast outline-none placeholder:text-secondary focus:border-brand/60"
							:placeholder="formatMessage(messages.chatPlaceholder)"
							@keyup.enter="sendMessage"
						/>
						<Button
							type="colored"
							color="brand"
							class="shrink-0"
							:disabled="!draft.trim() || sending"
							@click="sendMessage"
						>
							<SpinnerIcon v-if="sending" class="size-4 animate-spin" />
							<SendIcon v-else class="size-4" />
						</Button>
					</div>
				</footer>
			</aside>
		</div>
	</Teleport>
</template>
