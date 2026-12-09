import { invoke } from '@tauri-apps/api/core'

import steveSkinUrl from '@/assets/skins/steve.png'
import { renderSkinHead } from '@/platform/app-lib/skins/commands'

export type LocalPlatform = 'auto' | 'java' | 'bedrock'

export type LocalFriend = {
	id: string
	name: string
	platform: LocalPlatform
	note: string
	pinned: boolean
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
	platform: 'java' | 'bedrock'
	playersOnline: number | null
	playersMax: number | null
	version: string | null
}

export type RadarClient = 'kumo' | 'java' | 'bedrock' | 'unknown'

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
}

export type RadarResult = {
	friends: RadarFriend[]
	serverCount: number
	scannedAt: number
}

export type JoinResult = {
	kind: 'java' | 'bedrock'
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
	from: string
	text: string
	at: number
}

export type CloudBuildOffer = {
	type: 'build-offer'
	from: string
	manifest: BuildManifest
}

export type CloudServersOffer = {
	type: 'servers-offer'
	from: string
	servers: ServerSyncEntry[]
}

export type CloudEntry = CloudChatEntry | CloudBuildOffer | CloudServersOffer

export type CloudEvent =
	| { kind: 'status'; connected: boolean; nickname?: string | null }
	| { kind: 'presence' }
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

export async function friends_cloud_history(friend: string): Promise<CloudEntry[]> {
	return await invoke('plugin:friends|friends_cloud_history', { friend })
}

export async function friends_cloud_send(friend: string, text: string): Promise<void> {
	return await invoke('plugin:friends|friends_cloud_send', { friend, text })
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

export function friendHeadUrl(name: string): Promise<string | null> {
	const key = name.trim().toLowerCase()
	const cached = headCache.get(key)
	if (cached) return cached

	const pending = (async () => {
		try {
			const skin = await friends_skin(name)
			if (skin) {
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
