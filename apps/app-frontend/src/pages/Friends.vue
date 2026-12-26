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
import { computed, onMounted, onUnmounted, ref, watch } from 'vue'

import { sidebarModules } from '@/app/runtime/sidebar-modules'

import {
	acceptKumoFriendship,
	deleteKumoFriendship,
	findKumoProfileByExactUsername,
	getKumoCredentials,
	type KumoFriendEntry,
	loadKumoFriendEntries,
	sendKumoFriendRequest,
} from '@/app/runtime/kumo-supabase'
import FriendChatPanel from '@/components/ui/friends/FriendChatPanel.vue'
import FriendHead from '@/components/ui/friends/FriendHead.vue'
import { get_default_user } from '@/helpers/auth'
import { toError } from '@/helpers/errors'
import {
	type CloudConversation,
	type CloudEvent,
	friends_cloud_conversations,
	friends_join,
	friends_notifications_set,
	friends_radar_scan,
	local_friend_add,
	local_friend_remove,
	local_friend_update,
	local_friend_upsert_kumo,
	lookup_minecraft_player,
	local_friends_list,
	type LocalFriendsFile,
	type RadarFriend,
	type RadarResult,
} from '@/helpers/friends-local'
import { login, type ModrinthCredentials } from '@/helpers/mr_auth'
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
		defaultMessage: 'Auto radar: scanned {count}, responded {responded}',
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
			'Add a nickname — the radar checks servers saved in your game instances.',
	},
	online: { id: 'app.friends-page.online', defaultMessage: 'Online' },
	offline: { id: 'app.friends-page.offline', defaultMessage: 'Offline' },
	playingViaKumo: {
		id: 'app.friends-page.playing-via-kumo',
		defaultMessage: 'Playing via Kumo app',
	},
	javaClient: { id: 'app.friends-page.java-client', defaultMessage: 'Java client' },

	join: { id: 'app.friends-page.join', defaultMessage: 'Join' },
	joining: { id: 'app.friends-page.joining', defaultMessage: 'Joining…' },
	chat: { id: 'app.friends-page.chat', defaultMessage: 'Chat & co-op' },
	streak: { id: 'app.friends-page.streak', defaultMessage: '{days} days in a row' },
	pin: { id: 'app.friends-page.pin', defaultMessage: 'Pin to top' },
	unpin: { id: 'app.friends-page.unpin', defaultMessage: 'Unpin' },
	remove: { id: 'app.friends-page.remove', defaultMessage: 'Remove friend' },
	notePlaceholder: {
		id: 'app.friends-page.note-placeholder',
		defaultMessage: 'Note, e.g. “Java / friend”',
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
	tabFriends: { id: 'app.friends-page.tab-friends', defaultMessage: 'Friends' },
	tabMessages: { id: 'app.friends-page.tab-messages', defaultMessage: 'Messages' },
	messagesEmptyTitle: {
		id: 'app.friends-page.messages-empty-title',
		defaultMessage: 'No conversations yet',
	},
	messagesEmptyText: {
		id: 'app.friends-page.messages-empty-text',
		defaultMessage: 'Open a friend and write the first message — it is stored on this PC.',
	},
	messagesSearch: {
		id: 'app.friends-page.messages-search',
		defaultMessage: 'Search chats…',
	},
	previewBuild: {
		id: 'app.friends-page.preview-build',
		defaultMessage: 'Build offer',
	},
	previewServers: {
		id: 'app.friends-page.preview-servers',
		defaultMessage: 'Server list offer',
	},
	groupPinned: { id: 'app.friends-page.group-pinned', defaultMessage: 'Pinned' },
	groupPlaying: { id: 'app.friends-page.group-playing', defaultMessage: 'Playing now' },
	groupOnline: { id: 'app.friends-page.group-online', defaultMessage: 'Online' },
	groupOffline: { id: 'app.friends-page.group-offline', defaultMessage: 'Offline' },
	yesterday: { id: 'app.friends-page.yesterday', defaultMessage: 'yesterday' },
	incomingRequests: {
		id: 'app.friends-page.incoming-requests',
		defaultMessage: 'Friend requests',
	},
	outgoingRequests: {
		id: 'app.friends-page.outgoing-requests',
		defaultMessage: 'Sent requests',
	},
	accept: { id: 'app.friends-page.accept', defaultMessage: 'Accept' },
	decline: { id: 'app.friends-page.decline', defaultMessage: 'Decline' },
	cancelRequest: { id: 'app.friends-page.cancel-request', defaultMessage: 'Cancel' },
	requestSent: { id: 'app.friends-page.request-sent', defaultMessage: 'Friend request sent' },
	requestAccepted: {
		id: 'app.friends-page.request-accepted',
		defaultMessage: 'Friend request accepted',
	},
	requestDeclined: {
		id: 'app.friends-page.request-declined',
		defaultMessage: 'Request removed',
	},
	searchEmpty: { id: 'app.friends-page.search-empty', defaultMessage: 'No players found' },
	searchFailed: { id: 'app.friends-page.search-failed', defaultMessage: 'Could not verify the player. Please try again.' },
	alreadyFriends: {
		id: 'app.friends-page.already-friends',
		defaultMessage: 'Already friends',
	},
	requestPending: {
		id: 'app.friends-page.request-pending',
		defaultMessage: 'Request pending',
	},
	playerNotFound: {
		id: 'app.friends-page.player-not-found',
		defaultMessage: 'No player exists with this nickname',
	},
	kumoFriendsUnavailable: {
		id: 'app.friends-page.kumo-unavailable',
		defaultMessage: 'Could not connect to Kumo friends',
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
const activeTab = ref<'friends' | 'messages'>('friends')
const conversations = ref<CloudConversation[]>([])
const chatFilter = ref('')
const kumoCredentials = ref<ModrinthCredentials | null>(null)
const kumoJwtExpired = ref(false)
const kumoEntries = ref<KumoFriendEntry[]>([])
const kumoFriendshipsAvailable = ref(true)
type PlayerSearchResult = {
	id: string
	username: string
	avatarUrl: string | null
	kind: 'kumo' | 'java'
	minecraftUsername: string | null
}
const searchResults = ref<PlayerSearchResult[]>([])
const searchFailed = ref(false)
const playerNotFound = ref(false)
const searchLoading = ref(false)
const addingProfileId = ref<string | null>(null)
const requestBusyId = ref<string | null>(null)

let toastTimer: number | undefined
let scanInterval: number | undefined
let tickInterval: number | undefined
let cloudUnlisten: UnlistenFn | undefined
let searchTimer: number | undefined
let kumoUnavailableNotified = false
let profileInterval: number | undefined
let profileGeneration = 0
let disposed = false
const moduleRequests = new AbortController()

watch(() => sidebarModules.value.friends, (enabled) => {
	if (!enabled) moduleRequests.abort()
}, { flush: 'sync' })
const activeProfile = ref<string | null>(null)

function friendsCacheKey(profile: string): string {
	return `kumo_friends_${profile}`
}

function readFriendsCache(profile: string, userId: string): KumoFriendEntry[] {
	try {
		const value = JSON.parse(localStorage.getItem(friendsCacheKey(profile)) ?? 'null') as {
			userId?: string
			entries?: KumoFriendEntry[]
		} | null
		return value?.userId === userId && Array.isArray(value.entries)
			? value.entries.map((entry) => ({ ...entry, avatarUrl: entry.profile?.avatar_url?.trim() || '' }))
			: []
	} catch {
		return []
	}
}

async function checkActiveProfile() {
	try {
		const profile = (await get_default_user()) ?? 'local'
		if (disposed || !sidebarModules.value.friends) return
		if (profile !== activeProfile.value) activeProfile.value = profile
	} catch {
		return
	}
}

const kumoActive = computed(() => Boolean(kumoCredentials.value))
const acceptedEntries = computed(() =>
	kumoEntries.value.filter((entry) => entry.status === 'accepted'),
)
const incomingRequests = computed(() => {
	const acceptedIds = new Set(acceptedEntries.value.map((entry) => entry.userId))
	return kumoEntries.value.filter((entry) => entry.incoming && !acceptedIds.has(entry.userId))
})
const outgoingRequests = computed(() => {
	const acceptedIds = new Set(acceptedEntries.value.map((entry) => entry.userId))
	const incomingIds = new Set(incomingRequests.value.map((entry) => entry.userId))
	return kumoEntries.value.filter(
		(entry) => entry.outgoing && !acceptedIds.has(entry.userId) && !incomingIds.has(entry.userId),
	)
})

function relationFor(profileId: string): 'friend' | 'pending' | null {
	const entries = kumoEntries.value.filter((item) => item.userId === profileId)
	if (entries.length === 0) return null
	if (entries.some((item) => item.status === 'accepted')) return 'friend'
	return entries.some((item) => item.status !== 'accepted') ? 'pending' : null
}

const friends = computed<RadarFriend[]>(() => {
	const liveById = new Map<string, RadarFriend>()
	const liveByName = new Map<string, RadarFriend>()
	for (const friend of radar.value?.friends ?? []) {
		liveById.set(friend.id, friend)
		liveByName.set(friend.name.trim().toLowerCase(), friend)
	}
	const localByName = new Map(
		data.value.friends.map((friend) => [friend.name.trim().toLowerCase(), friend]),
	)

	let base: Array<{
		id: string
		name: string
		note: string
		pinned: boolean
		avatarUrl?: string | null
	}>
	if (kumoActive.value && kumoFriendshipsAvailable.value) {
		base = acceptedEntries.value.map((entry) => {
			const local = localByName.get(entry.username.trim().toLowerCase())
			return {
				id: local?.id ?? entry.userId,
				name: entry.username,
				note: local?.note ?? '',
				pinned: local?.pinned ?? false,
				avatarUrl: entry.avatarUrl,
			}
		})
		const kumoNames = new Set(base.map((friend) => friend.name.toLowerCase()))
		base.push(...data.value.friends
			.filter((friend) => friend.source === 'java' && !kumoNames.has(friend.name.toLowerCase()))
			.map((friend) => ({
				id: friend.id, name: friend.name, note: friend.note,
				pinned: friend.pinned, avatarUrl: friend.avatarUrl,
			})))
	} else {
		base = data.value.friends.map((friend) => ({
			id: friend.id,
			name: friend.name,
			note: friend.note,
			pinned: friend.pinned,
			avatarUrl: friend.avatarUrl,
		}))
	}

	return base
		.map<RadarFriend>((friend) => {
			const key = friend.name.trim().toLowerCase()
			const online = liveByName.get(key) ?? liveById.get(friend.id)
			const avatarUrl = friend.avatarUrl ?? online?.avatarUrl ?? null
			return online
				? {
						...online,
						id: friend.id,
						name: friend.name,
						note: friend.note,
						pinned: friend.pinned,
						avatarUrl,
					}
				: {
						id: friend.id,
						name: friend.name,
						note: friend.note,
						pinned: friend.pinned,
						avatarUrl,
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

const conversationByKey = computed(() => {
	const map = new Map<string, CloudConversation>()
	for (const conversation of conversations.value) map.set(conversation.key, conversation)
	return map
})
const unreadTotal = computed(() =>
	conversations.value.reduce((total, conversation) => total + conversation.unread, 0),
)
const unreadFor = (friend: RadarFriend) =>
	conversationByKey.value.get(friend.name.trim().toLowerCase())?.unread ?? 0
const streakFor = (friend: RadarFriend) =>
	conversationByKey.value.get(friend.name.trim().toLowerCase())?.streak ?? 0
const conversationOf = (friend: RadarFriend) =>
	conversationByKey.value.get(friend.name.trim().toLowerCase())
const snippetFor = (friend: RadarFriend): string => {
	const conversation = conversationOf(friend)
	return conversation ? conversationPreview(conversation) : ''
}
const lastAtFor = (friend: RadarFriend): string => {
	const conversation = conversationOf(friend)
	return conversation ? chatWhen(conversation.lastAt) : ''
}
const friendsByKey = computed(() => {
	const map = new Map<string, RadarFriend>()
	for (const friend of friends.value) map.set(friend.name.trim().toLowerCase(), friend)
	return map
})
const filteredConversations = computed(() => {
	const needle = chatFilter.value.trim().toLowerCase()
	if (!needle) return conversations.value
	return conversations.value.filter(
		(conversation) =>
			conversation.friend.toLowerCase().includes(needle) ||
			conversation.lastText.toLowerCase().includes(needle),
	)
})
const friendGroups = computed(() => {
	const shown = friends.value
	const pinned: RadarFriend[] = []
	const playing: RadarFriend[] = []
	const online: RadarFriend[] = []
	const offline: RadarFriend[] = []
	for (const friend of shown) {
		if (friend.pinned) {
			pinned.push(friend)
		} else {
			const playingNow = isPlaying(friend)
			if (playingNow) {
				playing.push(friend)
			} else if (friend.online) {
				online.push(friend)
			} else {
				offline.push(friend)
			}
		}
	}
	return [
		{ id: 'pinned', label: messages.groupPinned, items: pinned },
		{ id: 'playing', label: messages.groupPlaying, items: playing },
		{ id: 'online', label: messages.groupOnline, items: online },
		{ id: 'offline', label: messages.groupOffline, items: offline },
	].filter((group) => group.items.length > 0)
})

function isPlaying(friend: RadarFriend): boolean {
	return friend.online && friend.servers.length > 0
}

function conversationPreview(conversation: CloudConversation): string {
	if (conversation.lastKind === 'build-offer') return formatMessage(messages.previewBuild)
	if (conversation.lastKind === 'servers-offer') return formatMessage(messages.previewServers)
	return conversation.lastText
}

function chatWhen(ts: number): string {
	if (!ts) return ''
	const date = new Date(ts)
	const now = new Date()
	const yesterday = new Date(now.getTime() - 86_400_000)
	if (date.toDateString() === now.toDateString()) {
		return date.toLocaleTimeString(undefined, { hour: '2-digit', minute: '2-digit' })
	}
	if (date.toDateString() === yesterday.toDateString()) return formatMessage(messages.yesterday)
	return date.toLocaleDateString(undefined, { day: 'numeric', month: 'short' })
}

async function loadConversations() {
	try {
		const result = await friends_cloud_conversations()
		if (!disposed && sidebarModules.value.friends) conversations.value = result
	} catch {
		// chats folder may not exist yet
	}
}

function openConversation(conversation: CloudConversation) {
	const friend = friendsByKey.value.get(conversation.key)
	const entry = acceptedEntries.value.find(
		(item) => item.username.trim().toLowerCase() === conversation.key,
	)
	chatFriend.value = friend ?? {
		id: `cloud-${conversation.key}`,
		name: conversation.friend,
		note: '',
		pinned: false,
		online: false,
		client: 'unknown',
		kumoInstance: null,
		sessionSeconds: null,
		servers: [],
		avatarUrl: entry?.avatarUrl ?? null,
	}
}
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

	return null
}

function playingLabel(friend: RadarFriend): string | null {
	const server = friend.servers[0]
	if (!server) return null
	if (server.playersOnline != null && server.playersMax != null) {
		return `${server.name} · ${server.address} · ${server.playersOnline}/${server.playersMax}`
	}
	return server.name === server.address ? server.address : `${server.name} · ${server.address}`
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
	const generation = profileGeneration
	try {
		const file = await local_friends_list()
		if (generation !== profileGeneration) return
		data.value = file
		notificationsEnabled.value = data.value.settings.notifications
	} catch (error) {
		notifyError(formatMessage(messages.actionFailed), error)
	} finally {
		loading.value = false
	}
}

async function syncAcceptedFriendsToLocal(entries: KumoFriendEntry[]) {
	const generation = profileGeneration
	for (const entry of entries) {
		if (generation !== profileGeneration) return
		if (entry.status !== 'accepted') continue
		try {
			const file = await local_friend_upsert_kumo(
				entry.userId, entry.username, entry.minecraftUsername, entry.avatarUrl || null,
			)
			if (generation === profileGeneration) data.value = file
		} catch {
			// Keep displaying the Supabase entry if the local cache is unavailable.
		}
	}
}

async function loadKumoFriends() {
	const credentials = kumoCredentials.value
	const generation = profileGeneration
	const profile = activeProfile.value
	if (!credentials) {
		kumoEntries.value = []
		return
	}
	try {
		const result = await loadKumoFriendEntries(credentials, moduleRequests.signal)
		if (generation !== profileGeneration || credentials.user_id !== kumoCredentials.value?.user_id) return
		kumoFriendshipsAvailable.value = result.available
		if (result.available) {
			kumoEntries.value = result.entries
			if (profile) {
				try {
					localStorage.setItem(friendsCacheKey(profile), JSON.stringify({ userId: credentials.user_id, entries: result.entries }))
				} catch {}
			}
			await syncAcceptedFriendsToLocal(result.entries)
		} else if (!kumoUnavailableNotified) {
			kumoUnavailableNotified = true
			addNotification({
				type: 'error',
				title: formatMessage(messages.kumoFriendsUnavailable),
				text: 'Supabase table public.friendships is missing.',
			})
		}
	} catch (error) {
		if (generation !== profileGeneration) return
		if ((error as Error & { isJwtExpired?: boolean })?.isJwtExpired || toError(error).message.includes('JWT expired')) {
			kumoJwtExpired.value = true
			return
		}
		return
	}
}

async function refreshLogin() {
	try {
		await login('sign-in', true)
		kumoJwtExpired.value = false
		await initFriendsPage()
	} catch {
		// user canceled
	}
}

async function initFriendsPage() {
	const generation = profileGeneration
	const profile = activeProfile.value
	const credentials = await getKumoCredentials()
	if (generation !== profileGeneration) return
	kumoCredentials.value = credentials
	if (profile && credentials) kumoEntries.value = readFriendsCache(profile, credentials.user_id)
	await load()
	if (generation !== profileGeneration) return
	if (kumoCredentials.value) {
		await loadKumoFriends()
	}
	void scan()
}

async function scan() {
	if (scanning.value || disposed || !sidebarModules.value.friends) return
	scanning.value = true
	try {
		const result = await friends_radar_scan()
		if (!disposed && sidebarModules.value.friends) applyRadar(result)
	} catch {
		// radar is best-effort; the next tick retries
	} finally {
		scanning.value = false
	}
}

async function resolvePlayer(nickname: string): Promise<PlayerSearchResult | null> {
	const profile = await findKumoProfileByExactUsername(nickname, kumoCredentials.value?.session, moduleRequests.signal)
	if (disposed || !sidebarModules.value.friends) return null
	if (profile) {
		return {
			id: profile.id, username: profile.username, avatarUrl: profile.avatar_url || null,
			kind: 'kumo', minecraftUsername: profile.minecraft_username || null,
		}
	}
	const player = await lookup_minecraft_player(nickname)
	return player ? {
		id: player.id, username: player.username, avatarUrl: player.avatarUrl,
		kind: 'java', minecraftUsername: player.username,
	} : null
}

async function runSearch(query: string) {
	searchLoading.value = true
	try {
		const player = await resolvePlayer(query)
		if (friendName.value.trim() !== query) return
		searchResults.value = player && player.id !== kumoCredentials.value?.user_id ? [player] : []
		searchFailed.value = false
	} catch {
		if (friendName.value.trim() === query) {
			searchResults.value = []
			searchFailed.value = true
		}
	} finally {
		if (friendName.value.trim() === query) searchLoading.value = false
	}
}

function searchRelation(player: PlayerSearchResult): 'friend' | 'pending' | null {
	if (player.kind === 'kumo') {
		const relation = relationFor(player.id)
		if (relation) return relation
	}
	return data.value.friends.some((friend) =>
		friend.name.toLowerCase() === player.username.toLowerCase() && friend.source === player.kind,
	) ? 'friend' : null
}

async function addFriend() {
	const nickname = friendName.value.trim()
	if (addingFriend.value) return
	if (nickname.length < 3) {
		nicknameError.value = true
		return
	}
	nicknameError.value = false
	playerNotFound.value = false
	addingFriend.value = true
	try {
		const player = await resolvePlayer(nickname)
		if (!player || player.id === kumoCredentials.value?.user_id) {
			playerNotFound.value = true
			searchResults.value = []
			return
		}
		if (searchRelation(player)) return
		const credentials = kumoCredentials.value
		if (player.kind === 'kumo' && credentials) {
			await sendKumoFriendRequest(credentials, player.id)
			showBlueToast(formatMessage(messages.requestSent), player.username)
			await loadKumoFriends()
		} else {
			data.value = player.kind === 'kumo'
				? await local_friend_upsert_kumo(player.id, player.username, player.minecraftUsername, player.avatarUrl)
				: await local_friend_add(player.username)
			showBlueToast(formatMessage(messages.friendAdded), player.username)
			void scan()
		}
		friendName.value = ''
		searchResults.value = []
	} catch (error) {
		notifyError(formatMessage(messages.actionFailed), error)
	} finally {
		addingFriend.value = false
	}
}

async function addFriendProfile(profile: PlayerSearchResult) {
	if (addingProfileId.value) return
	addingProfileId.value = profile.id
	try {
		await addFriend()
	} finally {
		addingProfileId.value = null
	}
}

async function acceptRequest(entry: KumoFriendEntry) {
	const credentials = kumoCredentials.value
	if (!credentials || requestBusyId.value) return
	requestBusyId.value = entry.friendshipId
	try {
		await acceptKumoFriendship(credentials, entry.friendshipId)
		await loadKumoFriends()
		showBlueToast(formatMessage(messages.requestAccepted), entry.username)
		void scan()
	} catch (error) {
		notifyError(formatMessage(messages.actionFailed), error)
	} finally {
		requestBusyId.value = null
	}
}

async function removeRequest(entry: KumoFriendEntry, message: string) {
	const credentials = kumoCredentials.value
	if (!credentials || requestBusyId.value) return
	requestBusyId.value = entry.friendshipId
	try {
		await deleteKumoFriendship(credentials, entry.friendshipId)
		await loadKumoFriends()
		showBlueToast(message, entry.username)
	} catch (error) {
		notifyError(formatMessage(messages.actionFailed), error)
	} finally {
		requestBusyId.value = null
	}
}

function declineRequest(entry: KumoFriendEntry) {
	void removeRequest(entry, formatMessage(messages.requestDeclined))
}

function cancelOutgoingRequest(entry: KumoFriendEntry) {
	void removeRequest(entry, formatMessage(messages.requestDeclined))
}

async function removeFriend(friend: RadarFriend) {
	try {
		const credentials = kumoCredentials.value
		if (credentials && kumoFriendshipsAvailable.value) {
			const entry = acceptedEntries.value.find(
				(item) =>
					item.userId === friend.id ||
					item.username.trim().toLowerCase() === friend.name.trim().toLowerCase(),
			)
			if (entry) await deleteKumoFriendship(credentials, entry.friendshipId)
		}
		const local = data.value.friends.find(
			(item) =>
				item.id === friend.id ||
				item.name.trim().toLowerCase() === friend.name.trim().toLowerCase(),
		)
		if (local) {
			data.value = await local_friend_remove(local.id)
		}
		if (credentials) {
			await loadKumoFriends()
		}
		if (radar.value) {
			radar.value = {
				...radar.value,
				friends: radar.value.friends.filter(
					(item) =>
						item.id !== friend.id &&
						item.name.trim().toLowerCase() !== friend.name.trim().toLowerCase(),
				),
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
	void loadConversations()
}

function closeChat() {
	chatFriend.value = null
	void loadConversations()
}

function handleCloudEvent(event: { payload: CloudEvent }) {
	const payload = event.payload
	if (payload.kind === 'presence') {
		void scan()
		return
	}
	if (payload.kind === 'chat-list' || payload.kind === 'read') {
		void loadConversations()
		return
	}
	if (payload.kind !== 'dm') return
	void loadConversations()
	if (payload.message.type !== 'chat') return
	const friend = friends.value.find((item) => item.name.trim().toLowerCase() === payload.friend)
	if (!friend) return
	if (chatFriend.value?.name.trim().toLowerCase() === payload.friend) return
	addNotification({ type: 'info', title: friend.name, text: payload.message.text })
}

watch(friendName, (value) => {
	nicknameError.value = false
	playerNotFound.value = false
	searchFailed.value = false
	searchResults.value = []
	window.clearTimeout(searchTimer)
	const query = value.trim()
	if (query.length < 3) {
		searchResults.value = []
		searchLoading.value = false
		return
	}
	searchLoading.value = true
	searchTimer = window.setTimeout(() => void runSearch(query), 250)
})

watch(activeProfile, () => {
	profileGeneration += 1
	kumoEntries.value = []
	kumoCredentials.value = null
	kumoFriendshipsAvailable.value = true
	kumoJwtExpired.value = false
	data.value = { friends: [], servers: [], settings: { notifications: false, notificationsDecided: false } }
	radar.value = null
	chatFriend.value = null
	searchResults.value = []
	void initFriendsPage()
})

onMounted(async () => {
	breadcrumb.reset()
	const unlisten = await listen<CloudEvent>('friends://cloud-event', handleCloudEvent)
	if (disposed || !sidebarModules.value.friends) {
		unlisten()
		return
	}
	cloudUnlisten = unlisten
	void loadConversations()
	void checkActiveProfile()
	profileInterval = window.setInterval(() => void checkActiveProfile(), 1500)
	scanInterval = window.setInterval(() => {
		void scan()
		void loadKumoFriends()
	}, 30_000)
	tickInterval = window.setInterval(() => {
		now.value = Date.now()
	}, 1000)
})

onUnmounted(() => {
	disposed = true
	profileGeneration += 1
	moduleRequests.abort()
	cloudUnlisten?.()
	window.clearInterval(scanInterval)
	window.clearInterval(tickInterval)
	window.clearInterval(profileInterval)
	window.clearTimeout(toastTimer)
	window.clearTimeout(searchTimer)
	scanInterval = undefined
	tickInterval = undefined
	searchTimer = undefined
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
				class="flex w-fit items-center gap-1 rounded-xl border border-solid border-surface-4 bg-surface-2 p-1"
			>
				<button
					type="button"
					class="flex items-center gap-2 rounded-lg px-4 py-2 text-sm font-semibold transition"
					:class="
						activeTab === 'friends'
							? 'bg-brand text-white shadow'
							: 'bg-transparent text-secondary hover:text-contrast'
					"
					@click="activeTab = 'friends'"
				>
					<UsersIcon class="size-4" />
					{{ formatMessage(messages.tabFriends) }}
				</button>
				<button
					type="button"
					class="flex items-center gap-2 rounded-lg px-4 py-2 text-sm font-semibold transition"
					:class="
						activeTab === 'messages'
							? 'bg-brand text-white shadow'
							: 'bg-transparent text-secondary hover:text-contrast'
					"
					@click="activeTab = 'messages'"
				>
					<MessageIcon class="size-4" />
					{{ formatMessage(messages.tabMessages) }}
					<span
						v-if="unreadTotal"
						class="flex h-5 min-w-5 items-center justify-center rounded-full px-1.5 text-[11px] font-bold"
						:class="activeTab === 'messages' ? 'bg-white/20 text-white' : 'bg-brand text-white'"
					>
						{{ unreadTotal > 9 ? '9+' : unreadTotal }}
					</span>
				</button>
			</div>

			<div v-if="kumoJwtExpired" class="flex flex-col items-center justify-center py-20 gap-4 text-center">
				<p class="m-0 text-sm text-secondary">Сесія Kumo закінчилася або refresh_token недійсний.</p>
				<Button type="colored" color="brand" @click="refreshLogin">
					Оновити вхід
				</Button>
			</div>
			<template v-else>
				<template v-if="activeTab === 'friends'">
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
				<p v-if="playerNotFound" class="m-0 -mt-3 pl-4 text-xs text-secondary">
					{{ formatMessage(messages.playerNotFound) }}
				</p>
				<p v-if="nicknameInvalid" class="m-0 -mt-3 pl-4 text-xs font-medium text-red">
					{{ formatMessage(messages.nicknameInvalid) }}
				</p>

				<div
					v-if="friendName.trim().length >= 3"
					class="overflow-hidden rounded-2xl border border-solid border-surface-4 bg-surface-2"
				>
					<div
						v-if="searchLoading"
						class="flex items-center gap-2 px-4 py-3 text-sm text-secondary"
					>
						<SpinnerIcon class="size-4 animate-spin" />
					</div>
					<div v-else-if="searchFailed" class="px-4 py-3 text-sm text-secondary">
						{{ formatMessage(messages.searchFailed) }}
					</div>
					<div v-else-if="searchResults.length === 0" class="px-4 py-3 text-sm text-secondary">
						{{ formatMessage(messages.searchEmpty) }}
					</div>
					<div v-else class="flex flex-col">
						<div
							v-for="profile in searchResults"
							:key="profile.id"
							class="flex items-center gap-3 border-0 border-b border-solid border-surface-4/70 px-4 py-2.5 last:border-b-0"
						>
							<FriendHead
								:name="profile.username"
								:avatar-url="profile.avatarUrl"
								size="sm"
							/>
							<div class="min-w-0 flex-1">
								<div class="truncate text-sm font-semibold text-contrast">
									{{ profile.username }}
								</div>
								<div class="truncate text-xs text-secondary">
								{{ profile.kind === 'kumo' ? 'Kumo' : 'Minecraft Java' }}
							</div>
						</div>
						<span
								v-if="searchRelation(profile) === 'friend'"
								class="shrink-0 text-xs font-medium text-secondary"
							>
								{{ formatMessage(messages.alreadyFriends) }}
							</span>
							<span
								v-else-if="searchRelation(profile) === 'pending'"
								class="shrink-0 text-xs font-medium text-secondary"
							>
								{{ formatMessage(messages.requestPending) }}
							</span>
							<Button
								v-else
								type="colored"
								color="brand"
								size="sm"
								:disabled="addingProfileId === profile.id"
								@click="addFriendProfile(profile)"
							>
								<SpinnerIcon
									v-if="addingProfileId === profile.id"
									class="size-4 animate-spin"
								/>
								<PlusIcon v-else class="size-4" />
								{{ formatMessage(messages.addFriend) }}
							</Button>
						</div>
					</div>
				</div>

				<div
					v-if="kumoActive && (incomingRequests.length > 0 || outgoingRequests.length > 0)"
					class="flex flex-col gap-4"
				>
					<section v-if="incomingRequests.length > 0" class="flex flex-col gap-3">
						<div class="flex items-center gap-2">
							<h2 class="m-0 text-xs font-bold uppercase tracking-wide text-secondary">
								{{ formatMessage(messages.incomingRequests) }}
							</h2>
							<span
								class="rounded-full bg-surface-4 px-2 py-0.5 text-[11px] font-semibold text-secondary"
							>
								{{ incomingRequests.length }}
							</span>
						</div>
						<div class="grid gap-3 md:grid-cols-2">
							<article
								v-for="entry in incomingRequests"
								:key="entry.friendshipId"
								class="flex items-center gap-3 rounded-2xl border border-solid border-surface-4 bg-surface-2 p-3"
							>
								<FriendHead
									:name="entry.username"
									:avatar-url="entry.avatarUrl"
									size="sm"
								/>
								<div class="min-w-0 flex-1 truncate text-sm font-semibold text-contrast">
									{{ entry.username }}
								</div>
								<Button
									type="colored"
									color="brand"
									size="sm"
									:disabled="requestBusyId === entry.friendshipId"
									@click="acceptRequest(entry)"
								>
									<SpinnerIcon
										v-if="requestBusyId === entry.friendshipId"
										class="size-4 animate-spin"
									/>
									{{ formatMessage(messages.accept) }}
								</Button>
								<Button
									type="quiet"
									size="sm"
									:disabled="requestBusyId === entry.friendshipId"
									@click="declineRequest(entry)"
								>
									{{ formatMessage(messages.decline) }}
								</Button>
							</article>
						</div>
					</section>
					<section v-if="outgoingRequests.length > 0" class="flex flex-col gap-3">
						<div class="flex items-center gap-2">
							<h2 class="m-0 text-xs font-bold uppercase tracking-wide text-secondary">
								{{ formatMessage(messages.outgoingRequests) }}
							</h2>
							<span
								class="rounded-full bg-surface-4 px-2 py-0.5 text-[11px] font-semibold text-secondary"
							>
								{{ outgoingRequests.length }}
							</span>
						</div>
						<div class="grid gap-3 md:grid-cols-2">
							<article
								v-for="entry in outgoingRequests"
								:key="entry.friendshipId"
								class="flex items-center gap-3 rounded-2xl border border-solid border-surface-4 bg-surface-2 p-3"
							>
								<FriendHead
									:name="entry.username"
									:avatar-url="entry.avatarUrl"
									size="sm"
								/>
								<div class="min-w-0 flex-1 truncate text-sm font-semibold text-contrast">
									{{ entry.username }}
								</div>
								<Button
									type="quiet"
									size="sm"
									:disabled="requestBusyId === entry.friendshipId"
									@click="cancelOutgoingRequest(entry)"
								>
									{{ formatMessage(messages.cancelRequest) }}
								</Button>
							</article>
						</div>
					</section>
				</div>

				<div class="flex flex-wrap items-center gap-2 text-xs text-secondary">
					<span class="relative flex size-2">
						<span
							class="absolute inline-flex size-full animate-ping rounded-full bg-brand opacity-60"
						/>
						<span class="relative inline-flex size-2 rounded-full bg-brand" />
					</span>
					<span v-if="radar">
						{{ formatMessage(messages.radarLabel, { count: radar.serverCount, responded: radar.respondedCount }) }}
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

				<div v-else class="flex flex-col gap-5">
					<section v-for="group in friendGroups" :key="group.id" class="flex flex-col gap-3">
						<div class="flex items-center gap-2">
							<h2 class="m-0 text-xs font-bold uppercase tracking-wide text-secondary">
								{{ formatMessage(group.label) }}
							</h2>
							<span
								class="rounded-full bg-surface-4 px-2 py-0.5 text-[11px] font-semibold text-secondary"
							>
								{{ group.items.length }}
							</span>
						</div>
						<div class="grid gap-4 md:grid-cols-2 2xl:grid-cols-3">
							<article
								v-for="friend in group.items"
								:key="friend.id"
								class="group relative flex flex-col gap-4 overflow-hidden rounded-2xl border border-solid border-surface-4 bg-surface-2 p-4 transition hover:border-brand/50"
							>
								<div
									class="pointer-events-none absolute -right-16 -top-16 size-40 rounded-full bg-brand/10 blur-2xl transition group-hover:bg-brand/20"
								/>

								<div class="relative flex items-start gap-4">
									<FriendHead
										:name="friend.name"
										:avatar-url="friend.avatarUrl"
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
											<span
												v-if="unreadFor(friend)"
												class="flex h-5 min-w-5 shrink-0 items-center justify-center rounded-full bg-brand px-1.5 text-[11px] font-bold text-white"
											>
												{{ unreadFor(friend) > 9 ? '9+' : unreadFor(friend) }}
											</span>
											<span
												v-if="streakFor(friend) >= 2"
												class="flex h-5 shrink-0 items-center gap-0.5 rounded-full bg-orange/15 px-1.5 text-[11px] font-bold text-orange"
												:title="formatMessage(messages.streak, { days: streakFor(friend) })"
											>
												🔥 {{ streakFor(friend) }}
											</span>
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
													friend.online
														? formatMessage(messages.online)
														: formatMessage(messages.offline)
												}}
											</span>
											<span v-if="sessionLabel(friend)" class="text-secondary">
												· {{ sessionLabel(friend) }}
											</span>
										</div>
										<p
											v-if="snippetFor(friend)"
											class="m-0 mt-1.5 flex min-w-0 items-center gap-2 truncate text-xs"
											:class="unreadFor(friend) ? 'font-medium text-contrast' : 'text-secondary'"
										>
											<span class="min-w-0 flex-1 truncate">{{ snippetFor(friend) }}</span>
											<span class="shrink-0 text-[10px] text-secondary">
												{{ lastAtFor(friend) }}
											</span>
										</p>
									</div>
									<div class="flex shrink-0 items-center">
										<IconButton
											type="quiet"
											size="sm"
											:label="
												friend.pinned ? formatMessage(messages.unpin) : formatMessage(messages.pin)
											"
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

								<div class="relative mt-auto flex min-w-0 items-center gap-2">
									<Button
										type="colored"
										color="brand"
										class="min-w-0 flex-1 !shrink !px-2"
										:disabled="!friend.servers.length || joiningId !== null"
										@click="join(friend)"
									>
										<SpinnerIcon v-if="joiningId === friend.id" class="size-4 animate-spin" />
										<PlayIcon v-else class="size-4" />
										<span class="min-w-0 truncate">
											{{
												joiningId === friend.id
													? formatMessage(messages.joining)
													: formatMessage(messages.join)
											}}
										</span>
									</Button>
									<Button
										type="outlined"
										color="brand"
										class="min-w-0 flex-1 !shrink !px-2"
										@click="openChat(friend)"
									>
										<MessageIcon class="size-4" />
										<span class="min-w-0 truncate">{{ formatMessage(messages.chat) }}</span>
									</Button>
								</div>
							</article>
						</div>
					</section>
				</div>
			</template>

			<template v-else>
				<div class="flex flex-col gap-4">
					<div
						class="flex items-center gap-3 rounded-2xl border border-solid border-surface-4 bg-surface-2 p-2 pl-4 transition focus-within:border-brand/60"
					>
						<MessageIcon class="size-5 shrink-0 text-brand" />
						<input
							v-model="chatFilter"
							type="text"
							:placeholder="formatMessage(messages.messagesSearch)"
							class="h-11 min-w-0 flex-1 border-0 bg-transparent text-base text-contrast outline-none placeholder:text-secondary"
						/>
					</div>

					<div
						v-if="filteredConversations.length === 0"
						class="flex flex-col items-center gap-3 rounded-2xl border border-dashed border-surface-4 bg-surface-2/60 px-6 py-16 text-center"
					>
						<div
							class="flex size-16 items-center justify-center rounded-2xl bg-brand-highlight text-brand"
						>
							<MessageIcon class="size-8" />
						</div>
						<h2 class="m-0 text-lg font-bold text-contrast">
							{{ formatMessage(messages.messagesEmptyTitle) }}
						</h2>
						<p class="m-0 max-w-md text-sm text-secondary">
							{{ formatMessage(messages.messagesEmptyText) }}
						</p>
					</div>

					<div
						v-else
						class="overflow-hidden rounded-2xl border border-solid border-surface-4 bg-surface-2"
					>
						<button
							v-for="conversation in filteredConversations"
							:key="conversation.key"
							type="button"
							class="flex w-full items-center gap-3 border-0 border-b border-solid border-surface-4/70 bg-transparent px-4 py-3 text-left transition last:border-b-0 hover:bg-surface-3"
							@click="openConversation(conversation)"
						>
							<div class="relative shrink-0">
								<FriendHead
									:name="conversation.friend"
									:avatar-url="friendsByKey.get(conversation.key)?.avatarUrl"
									size="sm"
								/>
								<span
									v-if="friendsByKey.get(conversation.key)?.online"
									class="absolute -right-0.5 -top-0.5 size-2.5 rounded-full border-2 border-solid border-surface-2 bg-green"
								/>
							</div>
							<div class="min-w-0 flex-1">
								<div class="flex items-center justify-between gap-2">
									<span class="truncate text-sm font-semibold text-contrast">
										{{ conversation.friend }}
									</span>
									<span class="shrink-0 text-[11px] text-secondary">
										{{ chatWhen(conversation.lastAt) }}
									</span>
								</div>
								<div class="mt-0.5 flex items-center justify-between gap-2">
									<span
										class="truncate text-xs"
										:class="conversation.unread ? 'font-medium text-contrast' : 'text-secondary'"
									>
										{{ conversationPreview(conversation) }}
									</span>
									<span
										v-if="conversation.unread"
										class="flex h-5 min-w-5 shrink-0 items-center justify-center rounded-full bg-brand px-1.5 text-[11px] font-bold text-white"
									>
										{{ conversation.unread > 9 ? '9+' : conversation.unread }}
									</span>
								</div>
							</div>
						</button>
					</div>
				</div>
			</template>
		</template>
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
			:key="chatFriend.id"
			:friend="chatFriend"
			@close="closeChat"
			@changed="scan"
			@read="loadConversations"
			@sent="loadConversations"
		/>
	</div>
</template>
