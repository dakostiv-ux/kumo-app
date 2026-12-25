<script setup lang="ts">
import {
	CheckCheckIcon,
	CheckIcon,
	DownloadIcon,
	MessageIcon,
	PlayIcon,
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
import {
	computed,
	nextTick,
	onMounted,
	onUnmounted,
	ref,
	shallowRef,
	useTemplateRef,
} from 'vue'

import FriendHead from '@/components/ui/friends/FriendHead.vue'
import { currentAccountIdentity } from '@/helpers/account-profile'
import { toError } from '@/helpers/errors'
import {
	type BuildManifest,
	type CloudChatEntry,
	type CloudEntry,
	type CloudEvent,
	friends_apply_build,
	friends_apply_servers,
	friends_cloud_chat,
	friends_cloud_mark_read,
	friends_cloud_send,
	friends_cloud_set_active,
	friends_cloud_status,
	friends_cloud_sync_build,
	friends_cloud_sync_servers,
	friends_cloud_typing,
	friends_open_world_to_lan,
	type RadarFriend,
	type ServerSyncEntry,
} from '@/helpers/friends-local'
import { list } from '@/helpers/instance'

defineOptions({ name: 'FriendChatPanel' })

const props = defineProps<{ friend: RadarFriend }>()
const emit = defineEmits<{ close: []; changed: []; read: []; sent: [] }>()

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
	openWorld: {
		id: 'app.friends-page.chat.open-world',
		defaultMessage: 'Open my world',
	},
	lanHint: {
		id: 'app.friends-page.chat.lan-hint',
		defaultMessage: 'First press Esc → Open to LAN in the game',
	},
	worldLaunching: {
		id: 'app.friends-page.chat.world-launching',
		defaultMessage: 'Launching the game…',
	},
	worldLaunched: {
		id: 'app.friends-page.chat.world-launched',
		defaultMessage: 'World opened to LAN',
	},
	openWorldMeta: {
		id: 'app.friends-page.chat.open-world-meta',
		defaultMessage: 'Join at {address}',
	},
	noBuild: {
		id: 'app.friends-page.chat.no-build',
		defaultMessage: 'You do not have any builds yet',
	},
	today: { id: 'app.friends-page.chat.today', defaultMessage: 'Today' },
	yesterday: { id: 'app.friends-page.chat.yesterday', defaultMessage: 'Yesterday' },
	typing: { id: 'app.friends-page.chat.typing', defaultMessage: '{name} is typing…' },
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
	sending?: boolean
}

type RenderRow =
	| { kind: 'day'; key: string; label: string }
	| { kind: 'msg'; key: string; item: ChatItem; time: string; own: boolean; read: boolean }

const meName = ref('')
const chat = ref<ChatItem[]>([])
const draft = ref('')
const sending = ref(false)
const busyAction = ref<'build' | 'servers' | null>(null)
const instanceOptions = shallowRef<ComboboxOption<string>[]>([])
const instanceId = ref('')
const latestInstanceId = ref('')
const launching = ref(false)
const cloudConnected = ref(true)
const showProfile = ref(false)
const peerReadAt = ref(0)
const peerTyping = ref(false)
const toast = ref<{ title: string; text?: string } | null>(null)

const chatBox = useTemplateRef<HTMLDivElement>('chatBox')
const composer = useTemplateRef<HTMLInputElement>('composer')
const seen = new Set<string>()
let nextId = 1
let unlisten: UnlistenFn | undefined
let toastTimer: number | undefined
let typingTimer: number | undefined
let typingSentAt = 0
let readOnFocus: (() => void) | undefined

const username = computed(() => meName.value || 'Kumo app')
const usernameLower = computed(() => username.value.trim().toLowerCase())

const rows = computed<RenderRow[]>(() => {
	const list: RenderRow[] = []
	let lastDay = ''
	for (const item of chat.value) {
		const at = item.entry.at || 0
		const day = dayKey(at)
		if (day && day !== lastDay) {
			lastDay = day
			list.push({ kind: 'day', key: `day-${day}-${item.id}`, label: dayLabel(at) })
		}
		list.push({
			kind: 'msg',
			key: `msg-${item.id}`,
			item,
			time: formatTime(at),
			own: item.own,
			read: item.own && !item.sending && at > 0 && at <= peerReadAt.value,
		})
	}
	return list
})

function dayKey(ts: number): string {
	return ts ? new Date(ts).toDateString() : ''
}

function dayLabel(ts: number): string {
	const date = new Date(ts)
	const now = new Date()
	const yesterday = new Date(now.getTime() - 86_400_000)
	if (date.toDateString() === now.toDateString()) return formatMessage(messages.today)
	if (date.toDateString() === yesterday.toDateString()) return formatMessage(messages.yesterday)
	return date.toLocaleDateString(undefined, { day: 'numeric', month: 'long' })
}

function formatTime(ts: number): string {
	if (!ts) return ''
	return new Date(ts).toLocaleTimeString(undefined, { hour: '2-digit', minute: '2-digit' })
}

function notifyError(title: string, error: unknown) {
	addNotification({ type: 'error', title, text: toError(error).message })
}

function showBlueToast(title: string, text?: string) {
	toast.value = { title, text }
	window.clearTimeout(toastTimer)
	toastTimer = window.setTimeout(() => {
		toast.value = null
	}, 3200)
}

function entryKey(entry: CloudEntry): string {
	if (entry.id) return `id:${entry.id}`
	if (entry.type === 'chat') return `chat:${entry.from}:${entry.at}:${entry.text}`
	return `${entry.type}:${entry.from}:${entry.at}`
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

async function markRead() {
	try {
		await friends_cloud_mark_read(props.friend.name)
		emit('read')
	} catch {
		// unread stays until the next successful call
	}
}

function handleEvent(event: { payload: CloudEvent }) {
	const payload = event.payload
	if (payload.kind === 'status') {
		cloudConnected.value = payload.connected
		return
	}
	if (payload.kind === 'read') {
		if (matchFriend(payload.friend)) peerReadAt.value = Math.max(peerReadAt.value, payload.at)
		return
	}
	if (payload.kind === 'typing') {
		if (!matchFriend(payload.friend)) return
		peerTyping.value = true
		window.clearTimeout(typingTimer)
		typingTimer = window.setTimeout(() => {
			peerTyping.value = false
		}, 4000)
		return
	}
	if (payload.kind !== 'dm' || !matchFriend(payload.friend)) return
	appendEntry(payload.message)
	peerTyping.value = false
	void markRead()
}

async function scrollChat() {
	await nextTick()
	const box = chatBox.value
	if (box) box.scrollTop = box.scrollHeight
}

function noteTyping() {
	if (!draft.value.trim()) return
	const now = Date.now()
	if (now - typingSentAt < 2500) return
	typingSentAt = now
	void friends_cloud_typing(props.friend.name)
}

async function sendMessage() {
	const text = draft.value.trim()
	if (!text || sending.value) return
	draft.value = ''
	sending.value = true
	const localId = `local-${Date.now()}-${nextId}`
	const item = toItem({
		type: 'chat',
		id: localId,
		from: username.value,
		text,
		at: Date.now(),
	})
	item.sending = true
	seen.add(entryKey(item.entry))
	chat.value.push(item)
	void scrollChat()
	try {
		const saved: CloudChatEntry = await friends_cloud_send(props.friend.name, text)
		item.entry = saved
		item.sending = false
		seen.add(entryKey(saved))
		emit('sent')
		void scrollChat()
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
		const item = toItem({
			type: 'build-offer',
			id: `local-offer-${Date.now()}`,
			from: username.value,
			at: Date.now(),
			manifest,
		})
		item.handled = true
		chat.value.push(item)
		void scrollChat()
		emit('sent')
		showBlueToast(formatMessage(messages.buildSent, { name: manifest.name }))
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
		emit('sent')
		showBlueToast(formatMessage(messages.serversSent, { count }))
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
		showBlueToast(formatMessage(messages.buildAccepted), message)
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
		showBlueToast(formatMessage(messages.serversAdded))
		emit('changed')
	} catch (error) {
		notifyError(formatMessage(messages.actionFailed), error)
	}
}

async function loadInstances() {
	try {
		const all = await list()
		all.sort((a, b) => a.name.localeCompare(b.name))
		const options: ComboboxOption<string>[] = [
			{ value: '', label: formatMessage(messages.latestBuild) },
		]
		let latestId = ''
		let latestPlayed = ''
		for (const instance of all) {
			options.push({ value: instance.id, label: instance.name })
			const played = instance.last_played ?? ''
			if (played > latestPlayed) {
				latestPlayed = played
				latestId = instance.id
			}
		}
		instanceOptions.value = options
		latestInstanceId.value = latestId
	} catch {
		instanceOptions.value = []
		latestInstanceId.value = ''
	}
}

async function openWorld() {
	if (launching.value) return
	const id = instanceId.value || latestInstanceId.value
	if (!id) {
		notifyError(formatMessage(messages.openWorld), new Error(formatMessage(messages.noBuild)))
		return
	}
	launching.value = true
	showBlueToast(formatMessage(messages.worldLaunching), formatMessage(messages.lanHint))
	try {
		// Open the world to LAN so the friend can join
		const result = await friends_open_world_to_lan(id)
		// Send an invitation card to the friend's chat
		await friends_cloud_send(props.friend.name, `🎮 ${formatMessage(messages.openWorld)} — ${result.message} (${formatMessage(messages.openWorldMeta, { address: 'localhost:25565' })})`)
		emit('sent')
		showBlueToast(formatMessage(messages.worldLaunched), result.message)
	} catch (error) {
		notifyError(formatMessage(messages.actionFailed), error)
	} finally {
		launching.value = false
	}
}

onMounted(async () => {
	void friends_cloud_set_active(props.friend.name)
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
		const snapshot = await friends_cloud_chat(props.friend.name)
		peerReadAt.value = snapshot.peerReadAt
		for (const entry of snapshot.messages) appendEntry(entry)
		if (snapshot.unread > 0) void markRead()
	} catch {
		chat.value = []
	}
	void markRead()
	readOnFocus = () => void markRead()
	window.addEventListener('focus', readOnFocus)
	void scrollChat()
	void loadInstances()
	void nextTick(() => composer.value?.focus())
})

onUnmounted(() => {
	void friends_cloud_set_active(null)
	if (unlisten) unlisten()
	if (readOnFocus) window.removeEventListener('focus', readOnFocus)
	window.clearTimeout(toastTimer)
	window.clearTimeout(typingTimer)
})
</script>

<template>
	<Teleport to="body">
		<div class="fixed inset-0 z-50 flex justify-end">
			<div class="absolute inset-0 bg-black/55" @click="emit('close')" />
			<aside
				class="relative flex h-full w-full max-w-[460px] flex-col overflow-hidden border-l border-solid border-surface-4 bg-surface-2 shadow-2xl"
			>
				<header
					class="flex shrink-0 items-center gap-3 border-b border-solid border-surface-4 px-4 py-3"
				>
					<FriendHead
						:name="friend.name"
						:avatar-url="friend.avatarUrl"
						size="md"
						class="cursor-pointer"
						@click="showProfile = true"
					/>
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

						<template v-for="row in rows" :key="row.key">
							<div
								v-if="row.kind === 'day'"
								class="my-1 flex items-center gap-2 text-[10px] font-semibold uppercase tracking-wide text-secondary"
							>
								<span class="h-px flex-1 bg-surface-4" />
								{{ row.label }}
								<span class="h-px flex-1 bg-surface-4" />
							</div>

							<div
								v-else-if="row.item.entry.type === 'chat'"
								class="flex flex-col"
								:class="row.own ? 'items-end' : 'items-start'"
							>
								<span class="mb-0.5 text-[10px] font-semibold text-secondary">
									{{ row.own ? username : row.item.entry.from }}
								</span>
								<span
									class="max-w-[85%] break-words rounded-xl px-3 py-1.5 text-sm"
									:class="row.own ? 'bg-brand text-white' : 'bg-surface-3 text-contrast'"
								>
									{{ row.item.entry.text }}
								</span>
								<span
									class="mt-0.5 flex items-center gap-1 text-[10px] text-secondary"
									:class="row.own ? 'pr-0.5' : 'pl-0.5'"
								>
									{{ row.time }}
									<template v-if="row.own">
										<SpinnerIcon v-if="row.item.sending" class="size-3 animate-spin" />
										<CheckCheckIcon v-else-if="row.read" class="size-3 text-brand" />
										<CheckIcon v-else class="size-3" />
									</template>
								</span>
							</div>

							<div
								v-else
								class="w-full rounded-xl border border-solid border-brand/40 bg-surface-3 p-3"
							>
								<div class="flex items-start gap-2">
									<DownloadIcon
										v-if="row.item.entry.type === 'build-offer'"
										class="mt-0.5 size-4 shrink-0 text-brand"
									/>
									<ServerPlusIcon v-else class="mt-0.5 size-4 shrink-0 text-brand" />
									<div class="min-w-0 flex-1">
										<p class="m-0 text-sm font-semibold text-contrast">
											<template v-if="row.item.entry.type === 'build-offer'">
												{{
													formatMessage(messages.offerBuild, {
														from: row.own ? username : row.item.entry.from,
													})
												}}
											</template>
											<template v-else>
												{{
													formatMessage(messages.offerServers, {
														from: row.own ? username : row.item.entry.from,
													})
												}}
											</template>
										</p>
										<p
											v-if="row.item.entry.type === 'build-offer'"
											class="m-0 mt-0.5 text-xs text-secondary"
										>
											{{ row.item.entry.manifest.name }} ·
											{{
												formatMessage(messages.offerBuildMeta, {
													version: row.item.entry.manifest.gameVersion,
													loader: row.item.entry.manifest.loader,
													count: row.item.entry.manifest.mods.length,
												})
											}}
										</p>
										<p v-else class="m-0 mt-0.5 text-xs text-secondary">
											{{
												formatMessage(messages.offerServersMeta, {
													count: row.item.entry.servers.length,
												})
											}}
										</p>
										<p class="m-0 mt-0.5 text-[10px] text-secondary">{{ row.time }}</p>
									</div>
								</div>
								<div
									v-if="row.item.entry.type === 'build-offer' && !row.own && !row.item.handled"
									class="mt-2 flex items-center gap-2"
								>
									<Button type="colored" color="brand" size="sm" @click="acceptBuild(row.item)">
										<CheckIcon class="size-4" />
										{{ formatMessage(messages.accept) }}
									</Button>
									<Button type="quiet" size="sm" @click="row.item.handled = true">
										{{ formatMessage(messages.decline) }}
									</Button>
								</div>
								<div
									v-else-if="
										row.item.entry.type === 'servers-offer' && !row.own && !row.item.handled
									"
									class="mt-2 flex items-center gap-2"
								>
									<Button type="colored" color="brand" size="sm" @click="acceptServers(row.item)">
										<CheckIcon class="size-4" />
										{{ formatMessage(messages.acceptServers) }}
									</Button>
									<Button type="quiet" size="sm" @click="row.item.handled = true">
										{{ formatMessage(messages.decline) }}
									</Button>
								</div>
							</div>
						</template>

						<div
							v-if="peerTyping"
							class="flex items-center gap-1.5 pl-0.5 text-[11px] text-secondary"
						>
							<span class="flex items-end gap-0.5">
								<span class="size-1 animate-bounce rounded-full bg-brand [animation-delay:-0.2s]" />
								<span
									class="size-1 animate-bounce rounded-full bg-brand/70 [animation-delay:-0.1s]"
								/>
								<span class="size-1 animate-bounce rounded-full bg-brand/50" />
							</span>
							{{ formatMessage(messages.typing, { name: friend.name }) }}
						</div>
					</div>
				</div>

				<footer class="shrink-0 border-t border-solid border-surface-4 bg-surface-2 px-4 pb-4 pt-3">
					<div class="flex flex-col gap-2">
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
								class="min-w-0 !shrink !px-2"
								:disabled="busyAction !== null"
								@click="syncBuild"
							>
								<SpinnerIcon v-if="busyAction === 'build'" class="size-4 animate-spin" />
								<DownloadIcon v-else class="size-4" />
								<span class="min-w-0 truncate">{{ formatMessage(messages.syncBuild) }}</span>
							</Button>
						</div>
						<div class="grid min-w-0 grid-cols-2 gap-2">
							<Button
								type="outlined"
								color="brand"
								size="sm"
								class="min-w-0 !shrink !px-2"
								:disabled="busyAction !== null"
								@click="syncServers"
							>
								<SpinnerIcon v-if="busyAction === 'servers'" class="size-4 animate-spin" />
								<ServerPlusIcon v-else class="size-4" />
								<span class="min-w-0 truncate">{{ formatMessage(messages.syncServers) }}</span>
							</Button>
							<Button
								type="outlined"
								color="brand"
								size="sm"
								class="min-w-0 !shrink !px-2"
								:disabled="busyAction !== null || launching"
								@click="openWorld"
							>
								<SpinnerIcon v-if="launching" class="size-4 animate-spin" />
								<PlayIcon v-else class="size-4" />
								<span class="min-w-0 truncate">{{ formatMessage(messages.openWorld) }}</span>
							</Button>
						</div>
						<p class="m-0 text-[11px] leading-snug text-secondary">
							{{ formatMessage(messages.lanHint) }}
						</p>
						<div class="flex min-w-0 items-center gap-2">
							<input
								ref="composer"
								v-model="draft"
								type="text"
								class="h-10 min-w-0 flex-1 rounded-xl border border-solid border-surface-4 bg-surface-1 px-3 text-sm text-contrast outline-none placeholder:text-secondary focus:border-brand/60"
								:placeholder="formatMessage(messages.chatPlaceholder)"
								@input="noteTyping"
								@keydown.enter.prevent="sendMessage"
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
					</div>
				</footer>

				<div
					v-if="showProfile"
					class="absolute inset-0 z-50 flex items-center justify-center bg-black/60 p-6"
					@click="showProfile = false"
				>
					<div
						class="flex w-full max-w-xs flex-col items-center gap-3 rounded-2xl border border-solid border-surface-4 bg-surface-2 p-6 shadow-2xl"
						@click.stop
					>
						<img
							:src="`https://mc-heads.net/body/${encodeURIComponent(friend.name)}`"
							:alt="friend.name"
							class="h-48 w-auto object-contain"
							draggable="false"
						/>
						<h3 class="m-0 text-lg font-bold text-contrast">{{ friend.name }}</h3>
						<p class="m-0 text-xs text-secondary">
							{{ friend.online ? 'В мережі' : 'Не в мережі' }}
						</p>
						<button
							type="button"
							class="mt-2 rounded-lg bg-brand px-4 py-1.5 text-sm font-semibold text-white"
							@click="showProfile = false"
						>
							Закрити
						</button>
					</div>
				</div>
			</aside>

			<Transition
				enter-active-class="transition duration-200 ease-out"
				enter-from-class="translate-y-2 opacity-0"
				enter-to-class="translate-y-0 opacity-100"
				leave-active-class="transition duration-150 ease-in"
				leave-from-class="translate-y-0 opacity-100"
				leave-to-class="translate-y-2 opacity-0"
			>
				<div
					v-if="toast"
					role="status"
					aria-live="polite"
					class="pointer-events-none fixed bottom-6 left-6 z-[60] flex max-w-sm items-start gap-3 rounded-xl bg-brand px-4 py-3 text-white shadow-xl"
				>
					<div
						class="mt-0.5 flex size-6 shrink-0 items-center justify-center rounded-full bg-white/15"
					>
						<CheckIcon class="size-4" />
					</div>
					<div class="min-w-0">
						<p class="m-0 text-sm font-semibold">{{ toast.title }}</p>
						<p v-if="toast.text" class="m-0 mt-0.5 text-xs text-white/80">
							{{ toast.text }}
						</p>
					</div>
				</div>
			</Transition>
		</div>
	</Teleport>
</template>
