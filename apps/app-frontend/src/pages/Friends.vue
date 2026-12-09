<script setup lang="ts">
import {
	BellIcon,
	CheckIcon,
	MessageIcon,
	PlayIcon,
	PlusIcon,
	RefreshCwIcon,
	SpinnerIcon,
	StarIcon,
	TrashIcon,
	UserPlusIcon,
	UsersIcon,
	WindowsIcon,
} from '@modrinth/assets'
import {
	Button,
	defineMessages,
	IconButton,
	injectNotificationManager,
	Toggle,
	useVIntl,
} from '@modrinth/ui'
import { listen, type UnlistenFn } from '@tauri-apps/api/event'
import { computed, onMounted, onUnmounted, ref } from 'vue'

import FriendChatPanel from '@/components/ui/friends/FriendChatPanel.vue'
import FriendHead from '@/components/ui/friends/FriendHead.vue'
import { toError } from '@/helpers/errors'
import {
	type CloudEvent,
	friends_join,
	friends_notifications_set,
	friends_radar_scan,
	local_friend_add,
	local_friend_remove,
	local_friend_update,
	local_friends_list,
	type LocalFriendsFile,
	type RadarFriend,
	type RadarResult,
} from '@/helpers/friends-local'
import { useRootBreadcrumb } from '@/shared/breadcrumbs'

defineOptions({ name: 'FriendsPage' })

const { formatMessage } = useVIntl()
const { addNotification } = injectNotificationManager()

const messages = defineMessages({
	heading: { id: 'app.friends-page.heading', defaultMessage: 'Friends' },
	subtitle: {
		id: 'app.friends-page.subtitle',
		defaultMessage: 'Add a friend — the auto radar finds the server they are playing on.',
	},
	nicknamePlaceholder: {
		id: 'app.friends-page.nickname-placeholder',
		defaultMessage: 'Enter a friend nickname…',
	},
	nicknameInvalid: {
		id: 'app.friends-page.nickname-invalid',
		defaultMessage: 'Enter a valid nickname of at least 3 characters',
	},
	addFriend: { id: 'app.friends-page.add-friend', defaultMessage: 'Add friend' },
	notificationPrompt: {
		id: 'app.friends-page.notification-prompt',
		defaultMessage: 'Get Windows notifications when a friend joins a game?',
	},
	notificationEnable: {
		id: 'app.friends-page.notification-enable',
		defaultMessage: 'Yes, enable',
	},
	notificationDecline: {
		id: 'app.friends-page.notification-decline',
		defaultMessage: 'No',
	},
	notificationsLabel: {
		id: 'app.friends-page.notifications-label',
		defaultMessage: 'Windows notifications',
	},
	notificationsOn: {
		id: 'app.friends-page.notifications-on',
		defaultMessage: 'Notifications enabled',
	},
	notificationsOff: {
		id: 'app.friends-page.notifications-off',
		defaultMessage: 'Notifications disabled',
	},
	radarLabel: {
		id: 'app.friends-page.radar-label',
		defaultMessage: 'Auto radar: {count} servers',
	},
	radarUpdated: {
		id: 'app.friends-page.radar-updated',
		defaultMessage: 'updated {time}',
	},
	refresh: { id: 'app.friends-page.refresh', defaultMessage: 'Refresh' },
	emptyTitle: {
		id: 'app.friends-page.empty-title',
		defaultMessage: 'Your friends will appear here',
	},
	emptyText: {
		id: 'app.friends-page.empty-text',
		defaultMessage:
			'Add a nickname — the radar scans your builds and popular servers to find your friend instantly.',
	},
	online: { id: 'app.friends-page.online', defaultMessage: 'Online' },
	offline: { id: 'app.friends-page.offline', defaultMessage: 'Offline' },
	playingViaKumo: {
		id: 'app.friends-page.playing-via-kumo',
		defaultMessage: 'Playing via Kumo app',
	},
	javaClient: { id: 'app.friends-page.java-client', defaultMessage: 'Java client' },
	bedrockClient: { id: 'app.friends-page.bedrock-client', defaultMessage: 'Bedrock client' },
	join: { id: 'app.friends-page.join', defaultMessage: 'Join' },
	joining: { id: 'app.friends-page.joining', defaultMessage: 'Joining…' },
	chat: { id: 'app.friends-page.chat', defaultMessage: 'Chat & co-op' },
	pin: { id: 'app.friends-page.pin', defaultMessage: 'Pin to top' },
	unpin: { id: 'app.friends-page.unpin', defaultMessage: 'Unpin' },
	remove: { id: 'app.friends-page.remove', defaultMessage: 'Remove friend' },
	notePlaceholder: {
		id: 'app.friends-page.note-placeholder',
		defaultMessage: 'Note, e.g. “Bedrock / friend”',
	},
	friendAdded: { id: 'app.friends-page.friend-added', defaultMessage: 'Friend added' },
	friendRemoved: { id: 'app.friends-page.friend-removed', defaultMessage: 'Friend removed' },
	actionFailed: {
		id: 'app.friends-page.action-failed',
		defaultMessage: 'Something went wrong',
	},
	joinFailed: {
		id: 'app.friends-page.join-failed',
		defaultMessage: 'Could not join the server',
	},
	sessionJustNow: {
		id: 'app.friends-page.session-just-now',
		defaultMessage: 'just started playing',
	},
	sessionMinutes: {
		id: 'app.friends-page.session-minutes',
		defaultMessage: '{count} min in game',
	},
	sessionHours: {
		id: 'app.friends-page.session-hours',
		defaultMessage: '{hours} h in game',
	},
	sessionHoursMinutes: {
		id: 'app.friends-page.session-hours-minutes',
		defaultMessage: '{hours} h {minutes} min in game',
	},
})

const breadcrumb = useRootBreadcrumb({
	slot: 'root',
	id: 'friends',
	label: formatMessage(messages.heading),
	to: '/friends',
	visual: { type: 'icon', component: UserPlusIcon },
})

const data = ref<LocalFriendsFile>({
	friends: [],
	servers: [],
	settings: { notifications: false, notificationsDecided: false },
})
const radar = ref<RadarResult | null>(null)
const loading = ref(true)
const scanning = ref(false)
const friendName = ref('')
const nicknameError = ref(false)
const addingFriend = ref(false)
const joiningId = ref<string | null>(null)
const chatFriend = ref<RadarFriend | null>(null)
const notificationsEnabled = ref(false)
const notifBusy = ref(false)
const now = ref(Date.now())
const sessions = ref<Record<string, { seconds: number; at: number }>>({})
const toast = ref<{ title: string; text: string } | null>(null)

let toastTimer: number | undefined
let scanInterval: number | undefined
let tickInterval: number | undefined
let cloudUnlisten: UnlistenFn | undefined

const friends = computed<RadarFriend[]>(() => {
	const live = new Map<string, RadarFriend>()
	for (const friend of radar.value?.friends ?? []) live.set(friend.id, friend)
	return data.value.friends
		.map<RadarFriend>((friend) => {
			const online = live.get(friend.id)
			return online
				? { ...online, name: friend.name, note: friend.note, pinned: friend.pinned }
				: {
						id: friend.id,
						name: friend.name,
						note: friend.note,
						pinned: friend.pinned,
						online: false,
						client: 'unknown',
						kumoInstance: null,
						sessionSeconds: null,
						servers: [],
					}
		})
		.sort((a, b) => {
			if (a.pinned !== b.pinned) return a.pinned ? -1 : 1
			if (a.online !== b.online) return a.online ? -1 : 1
			return a.name.localeCompare(b.name)
		})
})
const nicknameInvalid = computed(
	() =>
		nicknameError.value ||
		(friendName.value.trim().length > 0 && friendName.value.trim().length < 3),
)
const showPrompt = computed(() => !data.value.settings.notificationsDecided)
const scannedLabel = computed(() => {
	const at = radar.value?.scannedAt
	if (!at) return ''
	const time = new Intl.DateTimeFormat(undefined, {
		hour: '2-digit',
		minute: '2-digit',
	}).format(new Date(at))
	return formatMessage(messages.radarUpdated, { time })
})

function notifyError(title: string, error: unknown) {
	addNotification({ type: 'error', title, text: toError(error).message })
}

function showBlueToast(title: string, text: string) {
	toast.value = { title, text }
	window.clearTimeout(toastTimer)
	toastTimer = window.setTimeout(() => {
		toast.value = null
	}, 3200)
}

function formatSession(total: number): string {
	const minutes = Math.floor(total / 60)
	if (minutes < 1) return formatMessage(messages.sessionJustNow)
	if (minutes < 60) return formatMessage(messages.sessionMinutes, { count: minutes })
	const hours = Math.floor(minutes / 60)
	const rest = minutes % 60
	return rest
		? formatMessage(messages.sessionHoursMinutes, { hours, minutes: rest })
		: formatMessage(messages.sessionHours, { hours })
}

function sessionLabel(friend: RadarFriend): string | null {
	const base = sessions.value[friend.id]
	if (!base) return null
	const elapsed = Math.max(0, Math.floor((now.value - base.at) / 1000))
	return formatSession(base.seconds + elapsed)
}

function clientLabel(friend: RadarFriend): string | null {
	if (friend.client === 'kumo') {
		return friend.kumoInstance
			? `${formatMessage(messages.playingViaKumo)} · ${friend.kumoInstance}`
			: formatMessage(messages.playingViaKumo)
	}
	if (friend.client === 'java') return formatMessage(messages.javaClient)
	if (friend.client === 'bedrock') return formatMessage(messages.bedrockClient)
	return null
}

function playingLabel(friend: RadarFriend): string | null {
	const server = friend.servers[0]
	if (!server) return null
	if (server.playersOnline != null && server.playersMax != null) {
		return `${server.name} · ${server.playersOnline}/${server.playersMax}`
	}
	return server.name
}

function applyRadar(result: RadarResult) {
	radar.value = result
	const map: Record<string, { seconds: number; at: number }> = {}
	for (const friend of result.friends) {
		if (friend.sessionSeconds != null) {
			map[friend.id] = { seconds: friend.sessionSeconds, at: result.scannedAt }
		}
	}
	sessions.value = map
}

async function load() {
	try {
		data.value = await local_friends_list()
		notificationsEnabled.value = data.value.settings.notifications
	} catch (error) {
		notifyError(formatMessage(messages.actionFailed), error)
	} finally {
		loading.value = false
	}
}

async function scan() {
	if (scanning.value) return
	scanning.value = true
	try {
		applyRadar(await friends_radar_scan())
	} catch {
		// radar is best-effort; the next tick retries
	} finally {
		scanning.value = false
	}
}

async function addFriend() {
	const nickname = friendName.value.trim()
	if (addingFriend.value) return
	if (nickname.length < 3) {
		nicknameError.value = true
		return
	}
	nicknameError.value = false
	addingFriend.value = true
	try {
		data.value = await local_friend_add(nickname)
		friendName.value = ''
		showBlueToast(formatMessage(messages.friendAdded), nickname)
		void scan()
	} catch (error) {
		notifyError(formatMessage(messages.actionFailed), error)
	} finally {
		addingFriend.value = false
	}
}

async function removeFriend(friend: RadarFriend) {
	try {
		data.value = await local_friend_remove(friend.id)
		if (radar.value) {
			radar.value = {
				...radar.value,
				friends: radar.value.friends.filter((item) => item.id !== friend.id),
			}
		}
		if (chatFriend.value?.id === friend.id) chatFriend.value = null
		showBlueToast(formatMessage(messages.friendRemoved), friend.name)
	} catch (error) {
		notifyError(formatMessage(messages.actionFailed), error)
	}
}

async function togglePin(friend: RadarFriend) {
	try {
		data.value = await local_friend_update(friend.id, undefined, !friend.pinned)
	} catch (error) {
		notifyError(formatMessage(messages.actionFailed), error)
	}
}

async function saveNote(friend: RadarFriend, event: Event) {
	const note = (event.target as HTMLInputElement).value.trim()
	if (note === friend.note) return
	try {
		data.value = await local_friend_update(friend.id, note)
	} catch (error) {
		notifyError(formatMessage(messages.actionFailed), error)
	}
}

async function setNotifications(enabled: boolean) {
	if (notifBusy.value) return
	notifBusy.value = true
	try {
		data.value = await friends_notifications_set(enabled)
		notificationsEnabled.value = data.value.settings.notifications
		showBlueToast(formatMessage(enabled ? messages.notificationsOn : messages.notificationsOff), '')
	} catch (error) {
		notifyError(formatMessage(messages.actionFailed), error)
	} finally {
		notifBusy.value = false
	}
}

async function join(friend: RadarFriend) {
	const server = friend.servers[0]
	if (!server || joiningId.value) return
	joiningId.value = friend.id
	try {
		const result = await friends_join(server.address, server.platform)
		addNotification({ type: 'info', title: result.message, text: friend.name })
	} catch (error) {
		notifyError(formatMessage(messages.joinFailed), error)
	} finally {
		joiningId.value = null
	}
}

function openChat(friend: RadarFriend) {
	chatFriend.value = friend
}

function handleCloudEvent(event: { payload: CloudEvent }) {
	const payload = event.payload
	if (payload.kind === 'presence') {
		void scan()
		return
	}
	if (payload.kind !== 'dm' || payload.message.type !== 'chat') return
	const friend = friends.value.find((item) => item.name.trim().toLowerCase() === payload.friend)
	if (!friend) return
	if (chatFriend.value?.name.trim().toLowerCase() === payload.friend) return
	addNotification({ type: 'info', title: friend.name, text: payload.message.text })
}

onMounted(async () => {
	breadcrumb.reset()
	cloudUnlisten = await listen<CloudEvent>('friends://cloud-event', handleCloudEvent)
	void load()
	void scan()
	scanInterval = window.setInterval(() => void scan(), 30_000)
	tickInterval = window.setInterval(() => {
		now.value = Date.now()
	}, 1000)
})

onUnmounted(() => {
	cloudUnlisten?.()
	window.clearInterval(scanInterval)
	window.clearInterval(tickInterval)
	window.clearTimeout(toastTimer)
	scanInterval = undefined
	tickInterval = undefined
})
</script>

<template>
	<div class="box-border h-full overflow-y-auto p-6">
		<div class="mx-auto flex w-full max-w-6xl flex-col gap-5">
			<header class="flex flex-wrap items-start justify-between gap-4">
				<div class="flex items-center gap-3">
					<div
						class="flex size-11 shrink-0 items-center justify-center rounded-xl bg-brand-highlight text-brand"
					>
						<UsersIcon class="size-6" />
					</div>
					<div>
						<h1 class="m-0 text-2xl font-bold text-contrast">
							{{ formatMessage(messages.heading) }}
						</h1>
						<p class="m-0 mt-0.5 text-sm text-secondary">
							{{ formatMessage(messages.subtitle) }}
						</p>
					</div>
				</div>
				<div
					class="flex items-center gap-3 rounded-xl border border-solid border-surface-4 bg-surface-2 px-3 py-2"
				>
					<BellIcon
						class="size-5"
						:class="notificationsEnabled ? 'text-brand' : 'text-secondary'"
					/>
					<span class="text-sm font-medium text-contrast">
						{{ formatMessage(messages.notificationsLabel) }}
					</span>
					<Toggle
						:model-value="notificationsEnabled"
						:disabled="notifBusy"
						@update:model-value="setNotifications"
					/>
				</div>
			</header>

			<div
				v-if="showPrompt"
				class="flex flex-wrap items-center gap-4 rounded-2xl border border-solid border-brand/30 bg-brand-highlight px-4 py-3"
			>
				<div
					class="flex size-10 shrink-0 items-center justify-center rounded-xl bg-brand text-white"
				>
					<WindowsIcon class="size-5" />
				</div>
				<p class="m-0 min-w-[220px] flex-1 text-sm font-medium text-contrast">
					{{ formatMessage(messages.notificationPrompt) }}
				</p>
				<div class="flex items-center gap-2">
					<Button
						type="colored"
						color="brand"
						:disabled="notifBusy"
						@click="setNotifications(true)"
					>
						<SpinnerIcon v-if="notifBusy" class="size-4 animate-spin" />
						{{ formatMessage(messages.notificationEnable) }}
					</Button>
					<Button type="quiet" :disabled="notifBusy" @click="setNotifications(false)">
						{{ formatMessage(messages.notificationDecline) }}
					</Button>
				</div>
			</div>

			<div
				class="flex items-center gap-3 rounded-2xl border border-solid border-surface-4 bg-surface-2 p-2 pl-4 transition focus-within:border-brand/60"
			>
				<UserPlusIcon class="size-5 shrink-0 text-brand" />
				<input
					v-model="friendName"
					type="text"
					:placeholder="formatMessage(messages.nicknamePlaceholder)"
					class="h-11 min-w-0 flex-1 border-0 bg-transparent text-base text-contrast outline-none placeholder:text-secondary"
					@input="nicknameError = false"
					@keyup.enter="addFriend"
				/>
				<Button
					type="colored"
					color="brand"
					size="lg"
					:disabled="!friendName.trim() || addingFriend"
					@click="addFriend"
				>
					<SpinnerIcon v-if="addingFriend" class="size-4 animate-spin" />
					<PlusIcon v-else class="size-5" />
					{{ formatMessage(messages.addFriend) }}
				</Button>
			</div>
			<p v-if="nicknameInvalid" class="m-0 -mt-3 pl-4 text-xs font-medium text-red">
				{{ formatMessage(messages.nicknameInvalid) }}
			</p>

			<div class="flex flex-wrap items-center gap-2 text-xs text-secondary">
				<span class="relative flex size-2">
					<span
						class="absolute inline-flex size-full animate-ping rounded-full bg-brand opacity-60"
					/>
					<span class="relative inline-flex size-2 rounded-full bg-brand" />
				</span>
				<span v-if="radar">
					{{ formatMessage(messages.radarLabel, { count: radar.serverCount }) }}
					<span v-if="scannedLabel"> · {{ scannedLabel }}</span>
				</span>
				<SpinnerIcon v-if="scanning" class="size-3.5 animate-spin" />
				<IconButton
					type="quiet"
					size="sm"
					:label="formatMessage(messages.refresh)"
					:disabled="scanning"
					@click="scan"
				>
					<RefreshCwIcon class="size-4" :class="{ 'animate-spin': scanning }" />
				</IconButton>
			</div>

			<div v-if="loading" class="grid gap-4 md:grid-cols-2 2xl:grid-cols-3">
				<div
					v-for="index in 3"
					:key="index"
					class="h-[196px] animate-pulse rounded-2xl border border-solid border-surface-4 bg-surface-2"
				/>
			</div>

			<div
				v-else-if="friends.length === 0"
				class="flex flex-col items-center gap-3 rounded-2xl border border-dashed border-surface-4 bg-surface-2/60 px-6 py-16 text-center"
			>
				<div
					class="flex size-16 items-center justify-center rounded-2xl bg-brand-highlight text-brand"
				>
					<UsersIcon class="size-8" />
				</div>
				<h2 class="m-0 text-lg font-bold text-contrast">
					{{ formatMessage(messages.emptyTitle) }}
				</h2>
				<p class="m-0 max-w-md text-sm text-secondary">
					{{ formatMessage(messages.emptyText) }}
				</p>
			</div>

			<div v-else class="grid gap-4 md:grid-cols-2 2xl:grid-cols-3">
				<article
					v-for="friend in friends"
					:key="friend.id"
					class="group relative flex flex-col gap-4 overflow-hidden rounded-2xl border border-solid border-surface-4 bg-surface-2 p-4 transition hover:border-brand/50"
				>
					<div
						class="pointer-events-none absolute -right-16 -top-16 size-40 rounded-full bg-brand/10 blur-2xl transition group-hover:bg-brand/20"
					/>

					<div class="relative flex items-start gap-4">
						<FriendHead
							:name="friend.name"
							class="cursor-pointer transition hover:brightness-110"
							:title="formatMessage(messages.chat)"
							@click="openChat(friend)"
						/>
						<div class="min-w-0 flex-1">
							<div class="flex items-center gap-2">
								<h3
									class="m-0 cursor-pointer truncate text-lg font-bold text-contrast hover:underline"
									:title="formatMessage(messages.chat)"
									@click="openChat(friend)"
								>
									{{ friend.name }}
								</h3>
								<span v-if="friend.online" class="size-2 shrink-0 rounded-full bg-green" />
							</div>
							<input
								:value="friend.note"
								type="text"
								:placeholder="formatMessage(messages.notePlaceholder)"
								class="mt-1 w-full rounded-md border-0 bg-transparent px-0 py-0.5 text-xs text-secondary outline-none transition placeholder:text-secondary/70 focus:bg-surface-3 focus:px-1.5"
								@change="saveNote(friend, $event)"
							/>
							<div class="mt-1.5 flex flex-wrap items-center gap-2 text-xs">
								<span
									class="inline-flex items-center gap-1 font-medium"
									:class="friend.online ? 'text-green' : 'text-secondary'"
								>
									<span
										class="size-1.5 rounded-full"
										:class="friend.online ? 'bg-green' : 'bg-surface-5'"
									/>
									{{
										friend.online ? formatMessage(messages.online) : formatMessage(messages.offline)
									}}
								</span>
								<span v-if="sessionLabel(friend)" class="text-secondary">
									· {{ sessionLabel(friend) }}
								</span>
							</div>
						</div>
						<div class="flex shrink-0 items-center">
							<IconButton
								type="quiet"
								size="sm"
								:label="friend.pinned ? formatMessage(messages.unpin) : formatMessage(messages.pin)"
								@click="togglePin(friend)"
							>
								<StarIcon
									class="size-4"
									:class="friend.pinned ? 'fill-current text-brand' : 'text-secondary'"
								/>
							</IconButton>
							<IconButton
								type="quiet"
								size="sm"
								:label="formatMessage(messages.remove)"
								@click="removeFriend(friend)"
							>
								<TrashIcon class="size-4" />
							</IconButton>
						</div>
					</div>

					<div class="relative flex flex-wrap items-center gap-2">
						<span
							v-if="friend.client === 'kumo'"
							class="inline-flex max-w-full items-center gap-1.5 truncate rounded-full bg-brand px-2.5 py-1 text-xs font-semibold text-white"
						>
							<span class="size-1.5 shrink-0 rounded-full bg-white/80" />
							{{ clientLabel(friend) }}
						</span>
						<span
							v-else-if="clientLabel(friend)"
							class="inline-flex items-center gap-1.5 rounded-full bg-surface-4 px-2.5 py-1 text-xs font-medium text-secondary"
						>
							{{ clientLabel(friend) }}
						</span>
						<span
							v-if="playingLabel(friend)"
							class="inline-flex max-w-full items-center gap-1.5 truncate rounded-full bg-surface-4 px-2.5 py-1 text-xs font-medium text-secondary"
						>
							{{ playingLabel(friend) }}
						</span>
					</div>

					<div class="relative mt-auto flex items-center gap-2">
						<Button
							type="colored"
							color="brand"
							class="flex-1"
							:disabled="!friend.servers.length || joiningId !== null"
							@click="join(friend)"
						>
							<SpinnerIcon v-if="joiningId === friend.id" class="size-4 animate-spin" />
							<PlayIcon v-else class="size-4" />
							{{
								joiningId === friend.id
									? formatMessage(messages.joining)
									: formatMessage(messages.join)
							}}
						</Button>
						<Button type="outlined" color="brand" class="flex-1" @click="openChat(friend)">
							<MessageIcon class="size-4" />
							{{ formatMessage(messages.chat) }}
						</Button>
					</div>
				</article>
			</div>
		</div>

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
				class="fixed bottom-6 right-6 z-[60] flex max-w-sm items-start gap-3 rounded-xl bg-brand px-4 py-3 text-white shadow-xl"
			>
				<div
					class="mt-0.5 flex size-6 shrink-0 items-center justify-center rounded-full bg-white/15"
				>
					<CheckIcon class="size-4" />
				</div>
				<div class="min-w-0">
					<p class="m-0 text-sm font-semibold">{{ toast.title }}</p>
					<p v-if="toast.text" class="m-0 mt-0.5 truncate text-xs text-white/80">
						{{ toast.text }}
					</p>
				</div>
			</div>
		</Transition>

		<FriendChatPanel
			v-if="chatFriend"
			:friend="chatFriend"
			@close="chatFriend = null"
			@changed="scan"
		/>
	</div>
</template>
