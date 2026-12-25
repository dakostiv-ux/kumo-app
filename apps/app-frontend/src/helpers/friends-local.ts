import { invoke } from '@tauri-apps/api/core'

import steveSkinUrl from '@/assets/skins/steve.png'
import { renderSkinHead } from '@/platform/app-lib/skins/commands'

export type LocalPlatform = 'auto' | 'java'

export type LocalFriend = {
	id: string
	name: string
	platform: LocalPlatform
	note: string
	pinned: boolean
	source?: 'kumo' | 'java' | null
	avatarUrl?: string | null
	minecraftName?: string | null
	kumoId?: string | null
}

export type LocalServer = {
	id: string
	name: string
	address: string
	platform: LocalPlatform
}

export type FriendsSettings = {
	notifications: boolean
	notificationsDecided: boolean
}

export type LocalFriendsFile = {
	friends: LocalFriend[]
	servers: LocalServer[]
	settings: FriendsSettings
}

export type RadarMatch = {
	name: string
	address: string
	platform: 'java'
	playersOnline: number | null
	playersMax: number | null
	version: string | null
}

export type RadarClient = 'kumo' | 'java' | 'unknown'

export type RadarFriend = {
	id: string
	name: string
	note: string
	pinned: boolean
	online: boolean
	client: RadarClient
	kumoInstance: string | null
	sessionSeconds: number | null
	servers: RadarMatch[]
	avatarUrl?: string | null
}

export type RadarResult = {
	friends: RadarFriend[]
	serverCount: number
	respondedCount: number
	scannedAt: number
}

export type JoinResult = {
	kind: 'java'
	message: string
}

export type SkinData = {
	dataUrl: string
	slim: boolean
}

export type BuildMod = {
	versionId: string
	projectId: string
	name: string
}

export type BuildManifest = {
	name: string
	gameVersion: string
	loader: string
	loaderVersion: string | null
	mods: BuildMod[]
}

export type ServerSyncEntry = {
	name: string
	address: string
	platform: LocalPlatform
}

export type CloudStatus = {
	nickname: string | null
	connected: boolean
}

export type CloudChatEntry = {
	type: 'chat'
	id: string
	from: string
	text: string
	at: number
}

export type CloudBuildOffer = {
	type: 'build-offer'
	id: string
	from: string
	at: number
	manifest: BuildManifest
}

export type CloudServersOffer = {
	type: 'servers-offer'
	id: string
	from: string
	at: number
	servers: ServerSyncEntry[]
}

export type CloudEntry = CloudChatEntry | CloudBuildOffer | CloudServersOffer

export type CloudChatSnapshot = {
	messages: CloudEntry[]
	peerReadAt: number
	unread: number
}

export type CloudConversation = {
	key: string
	friend: string
	lastText: string
	lastAt: number
	lastKind: 'chat' | 'build-offer' | 'servers-offer'
	unread: number
	streak: number
}

export type CloudEvent =
	| { kind: 'status'; connected: boolean; nickname?: string | null }
	| { kind: 'presence' }
	| { kind: 'chat-list' }
	| { kind: 'read'; friend: string; at: number }
	| { kind: 'typing'; friend: string }
	| { kind: 'dm'; friend: string; message: CloudEntry }

export async function local_friends_list(): Promise<LocalFriendsFile> {
	return await invoke('plugin:friends|local_friends_list')
}

export async function local_friend_add(nickname: string): Promise<LocalFriendsFile> {
	return await invoke('plugin:friends|local_friend_add', { nickname })
}

export async function local_friend_remove(friendId: string): Promise<LocalFriendsFile> {
	return await invoke('plugin:friends|local_friend_remove', { friendId })
}

export async function local_friend_update(
	friendId: string,
	note?: string,
	pinned?: boolean,
): Promise<LocalFriendsFile> {
	return await invoke('plugin:friends|local_friend_update', { friendId, note, pinned })
}

export async function local_server_add(
	name: string,
	address: string,
	platform: LocalPlatform,
): Promise<LocalFriendsFile> {
	return await invoke('plugin:friends|local_server_add', { name, address, platform })
}

export async function local_server_remove(serverId: string): Promise<LocalFriendsFile> {
	return await invoke('plugin:friends|local_server_remove', { serverId })
}

export async function friends_radar_scan(): Promise<RadarResult> {
	return await invoke('plugin:friends|friends_radar_scan')
}

export async function friends_join(address: string, platform?: LocalPlatform): Promise<JoinResult> {
	return await invoke('plugin:friends|friends_join', { address, platform })
}

export async function friends_notifications_set(enabled: boolean): Promise<LocalFriendsFile> {
	return await invoke('plugin:friends|friends_notifications_set', { enabled })
}

export async function friends_skin(name: string): Promise<SkinData | null> {
	return await invoke('plugin:friends|friends_skin', { name })
}

export async function friends_build_manifest(instanceId: string): Promise<BuildManifest> {
	return await invoke('plugin:friends|friends_build_manifest', { instanceId })
}

export async function friends_apply_build(manifest: BuildManifest): Promise<string> {
	return await invoke('plugin:friends|friends_apply_build', { manifest })
}

export async function friends_apply_servers(servers: ServerSyncEntry[]): Promise<LocalFriendsFile> {
	return await invoke('plugin:friends|friends_apply_servers', { servers })
}

export async function friends_cloud_status(): Promise<CloudStatus> {
	return await invoke('plugin:friends|friends_cloud_status')
}

export async function friends_cloud_chat(friend: string): Promise<CloudChatSnapshot> {
	return await invoke('plugin:friends|friends_cloud_chat', { friend })
}

export async function friends_cloud_conversations(): Promise<CloudConversation[]> {
	return await invoke('plugin:friends|friends_cloud_conversations')
}

export async function friends_cloud_send(friend: string, text: string): Promise<CloudChatEntry> {
	return await invoke('plugin:friends|friends_cloud_send', { friend, text })
}

export async function friends_cloud_mark_read(friend: string): Promise<void> {
	return await invoke('plugin:friends|friends_cloud_mark_read', { friend })
}

export async function friends_cloud_set_active(friend: string | null): Promise<void> {
	return await invoke('plugin:friends|friends_cloud_set_active', { friend })
}

export async function friends_cloud_typing(friend: string): Promise<void> {
	return await invoke('plugin:friends|friends_cloud_typing', { friend })
}

export async function friends_cloud_sync_build(
	friend: string,
	instanceId?: string,
): Promise<BuildManifest> {
	return await invoke('plugin:friends|friends_cloud_sync_build', { friend, instanceId })
}

export async function friends_cloud_sync_servers(friend: string): Promise<number> {
	return await invoke('plugin:friends|friends_cloud_sync_servers', { friend })
}

export async function friends_open_world_to_lan(instanceId: string): Promise<JoinResult> {
	return await invoke('plugin:friends|friends_open_world_to_lan', { instanceId })
}

export type DetectedLauncher = {
	name: string
	folder: string
	kind: string
}

export async function cross_launcher_detect(): Promise<DetectedLauncher[]> {
	return await invoke('plugin:cross-launcher|cross_launcher_detect')
}

export async function cross_launcher_add_server(
	launcherKind: string,
	launcherFolder: string,
	serverName: string,
	serverAddress: string,
): Promise<void> {
	return await invoke('plugin:cross-launcher|cross_launcher_add_server', {
		launcherKind,
		launcherFolder,
		serverName,
		serverAddress,
	})
}

const headCache = new Map<string, Promise<string | null>>()

let steveHeadPromise: Promise<string | null> | null = null

function steveHead(): Promise<string | null> {
	if (!steveHeadPromise) {
		steveHeadPromise = (async () => {
			try {
				const blob = await (await fetch(steveSkinUrl)).blob()
				const dataUrl = await new Promise<string>((resolve, reject) => {
					const reader = new FileReader()
					reader.onload = () => resolve(reader.result as string)
					reader.onerror = () => reject(reader.error)
					reader.readAsDataURL(blob)
				})
				return await renderSkinHead({
					texture_key: 'friend-default-steve',
					variant: 'CLASSIC',
					texture: dataUrl,
					source: 'custom',
					is_equipped: false,
				})
			} catch {
				return null
			}
		})()
	}
	return steveHeadPromise
}

// A skin whose hat layer fully covers the face with a single flat colour
// renders as an empty white/dark square (e.g. the "fff" account), so such
// textures fall back to the default Steve head instead.
async function isBlankHeadTexture(dataUrl: string): Promise<boolean> {
	try {
		const image = new Image()
		image.src = dataUrl
		await image.decode()

		const canvas = document.createElement('canvas')
		canvas.width = 8
		canvas.height = 8
		const context = canvas.getContext('2d', { willReadFrequently: true })
		if (!context) return false

		context.clearRect(0, 0, 8, 8)
		context.drawImage(image, 8, 8, 8, 8, 0, 0, 8, 8)
		context.drawImage(image, 40, 8, 8, 8, 0, 0, 8, 8)

		const { data } = context.getImageData(0, 0, 8, 8)
		let blank = 0
		for (let index = 0; index < data.length; index += 4) {
			const alpha = data[index + 3]
			const nearWhite = data[index] > 230 && data[index + 1] > 230 && data[index + 2] > 230
			if (alpha < 16 || nearWhite) blank += 1
		}
		return blank / 64 >= 0.94
	} catch {
		return false
	}
}

// Consecutive days (ending today or yesterday) with at least one message.
// Returns 0 if the last message is older than yesterday.
export function computeStreak(messages: { at: number }[]): number {
	if (!messages.length) return 0
	const DAY = 86_400_000
	const now = Date.now()
	const today = Math.floor(now / DAY)
	const lastAt = messages[messages.length - 1].at * 1000
	const lastDay = Math.floor(lastAt / DAY)
	if (lastDay < today - 1) return 0
	let streak = 0
	let day = lastDay
	while (day >= 0) {
		const dayStart = day * DAY
		const dayEnd = dayStart + DAY
		const hasMessage = messages.some((m) => {
			const t = m.at * 1000
			return t >= dayStart && t < dayEnd
		})
		if (!hasMessage) break
		streak += 1
		day -= 1
	}
	return streak
}

export function friendHeadUrl(name: string): Promise<string | null> {
	const key = name.trim().toLowerCase()
	const cached = headCache.get(key)
	if (cached) return cached

	const pending = (async () => {
		try {
			const skin = await friends_skin(name)
			if (skin) {
				if (await isBlankHeadTexture(skin.dataUrl)) {
					return await steveHead()
				}
				return await renderSkinHead({
					texture_key: `friend-${key}-${skin.slim ? 'slim' : 'classic'}`,
					variant: skin.slim ? 'SLIM' : 'CLASSIC',
					texture: skin.dataUrl,
					source: 'custom',
					is_equipped: false,
				})
			}
		} catch {
			// fall through to the default Steve head
		}
		return await steveHead()
	})()

	headCache.set(key, pending)
	return pending
}

export type MinecraftPlayer = {
	username: string
	id: string
	avatarUrl: string
}

export async function lookup_minecraft_player(nickname: string): Promise<MinecraftPlayer | null> {
	return await invoke('plugin:friends|lookup_minecraft_player', { nickname })
}

export async function local_friend_upsert_kumo(
	kumoId: string,
	username: string,
	minecraftUsername: string | null,
	avatarUrl: string | null,
): Promise<LocalFriendsFile> {
	return await invoke('plugin:friends|local_friend_upsert_kumo', {
		kumoId, username, minecraftUsername, avatarUrl,
	})
}
