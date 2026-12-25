import type { Labrinth } from '@modrinth/api-client'
import { invoke } from '@tauri-apps/api/core'

import { isSupabaseJwt, resolveKumoAvatar, userFromCredentials } from '@/app/runtime/kumo-credentials'
import {
	asV3User,
	fetchKumoProfile,
	hydrateKumoUser,
	kumoProfileToUser,
	searchKumoProfiles,
	updateKumoProfile,
} from '@/app/runtime/kumo-supabase'
import { get as getStoredCredentials, type ModrinthCredentials } from '@/helpers/mr_auth'

async function getActiveKumoCredentials(): Promise<ModrinthCredentials | null> {
	try {
		const credentials = await getStoredCredentials()
		return credentials && isSupabaseJwt(credentials.session) ? credentials : null
	} catch {
		return null
	}
}

async function hasLegacyModrinthSession(): Promise<boolean> {
	try {
		const credentials = await getStoredCredentials()
		return Boolean(credentials?.session && !isSupabaseJwt(credentials.session))
	} catch {
		return false
	}
}

function isOwnKumoAccount(credentials: ModrinthCredentials, identifier: string): boolean {
	const value = identifier.trim().toLowerCase()
	if (!value) return false
	if (value === credentials.user_id.toLowerCase()) return true
	if (value === credentials.username?.trim().toLowerCase()) return true
	return value === userFromCredentials(credentials).username.trim().toLowerCase()
}

function bytesToDataUrl(image: Uint8Array, extension: string): string {
	let binary = ''
	const chunkSize = 0x8000
	for (let offset = 0; offset < image.length; offset += chunkSize) {
		binary += String.fromCharCode(...image.subarray(offset, offset + chunkSize))
	}
	const mime = extension === 'jpg' ? 'jpeg' : extension.replace(/^\./, '') || 'png'
	return `data:image/${mime};base64,${btoa(binary)}`
}

// Converts user profile links from rendered Markdown/any dynamic content into app routes.
export function parse_modrinth_user_link(href: string): string | null {
	try {
		const url = new URL(href)
		if (url.hostname !== 'modrinth.com' && url.hostname !== 'www.modrinth.com') return null

		const segments = url.pathname.split('/').filter(Boolean)
		if (segments[0]?.toLowerCase() !== 'user' || !segments[1] || segments.length > 3) return null

		const path = `/user/${encodeURIComponent(decodeURIComponent(segments[1]))}`
		return segments[2] ? `${path}/${encodeURIComponent(decodeURIComponent(segments[2]))}` : path
	} catch {
		return null
	}
}

export async function search_user(query: string): Promise<Labrinth.Users.v3.SearchUser[]> {
	if (await hasLegacyModrinthSession()) {
		return await invoke<Labrinth.Users.v3.SearchUser[]>('plugin:users|search_user', { query })
	}
	const credentials = await getActiveKumoCredentials()
	try {
		const profiles = await searchKumoProfiles(query, credentials?.session, 8)
		return profiles.map((profile) => ({
			id: profile.id,
			username: profile.username,
			avatar_url: profile.avatar_url ?? null,
		}))
	} catch {
		return []
	}
}

export async function get_user_profile(userId: string): Promise<Labrinth.Users.v3.User> {
	const credentials = await getActiveKumoCredentials()
	if (credentials) {
		const ownAccount = isOwnKumoAccount(credentials, userId)
		const profile =
			(await fetchKumoProfile(userId, credentials.session)) ??
			(ownAccount
				? await fetchKumoProfile(credentials.user_id, credentials.session)
				: null)
		if (profile) {
			const user = kumoProfileToUser(
				profile,
				ownAccount ? userFromCredentials(credentials) : undefined,
			)
			return { ...user, avatar_url: await resolveKumoAvatar(user.avatar_url) }
		}
		if (ownAccount) {
			const hydrated = await hydrateKumoUser(credentials)
			return asV3User(hydrated)
		}
		throw new Error(`Kumo user "${userId}" was not found`)
	}

	if (await hasLegacyModrinthSession()) {
		return await invoke<Labrinth.Users.v3.User>('plugin:users|get_user_profile', { userId })
	}

	const profile = await fetchKumoProfile(userId, null)
	if (profile) {
		const user = kumoProfileToUser(profile)
		return { ...user, avatar_url: await resolveKumoAvatar(user.avatar_url) }
	}
	throw new Error(`Kumo user "${userId}" was not found`)
}

export async function get_user_projects(userId: string): Promise<Labrinth.Projects.v3.Project[]> {
	if (await hasLegacyModrinthSession()) {
		return await invoke<Labrinth.Projects.v3.Project[]>('plugin:users|get_user_projects', {
			userId,
		})
	}
	return []
}

export async function get_user_organizations(
	userId: string,
): Promise<Labrinth.Organizations.v3.Organization[]> {
	if (await hasLegacyModrinthSession()) {
		return await invoke<Labrinth.Organizations.v3.Organization[]>(
			'plugin:users|get_user_organizations',
			{ userId },
		)
	}
	return []
}

export async function get_user_collections(
	userId: string,
): Promise<Labrinth.Collections.Collection[]> {
	if (await hasLegacyModrinthSession()) {
		return await invoke<Labrinth.Collections.Collection[]>('plugin:users|get_user_collections', {
			userId,
		})
	}
	return []
}

export async function patch_user(
	userId: string,
	patch: Partial<Pick<Labrinth.Users.v2.User, 'badges' | 'bio' | 'role' | 'username'>>,
): Promise<void> {
	const credentials = await getActiveKumoCredentials()
	if (credentials) {
		if (!isOwnKumoAccount(credentials, userId)) return
		const username = patch.username?.trim()
		if (!username) return
		await updateKumoProfile(credentials, { username })
		return
	}
	await invoke('plugin:users|patch_user', { userId, patch })
}

export async function change_user_avatar(
	userId: string,
	image: Uint8Array,
	extension: string,
): Promise<void> {
	const credentials = await getActiveKumoCredentials()
	if (credentials) {
		if (!isOwnKumoAccount(credentials, userId)) return
		await updateKumoProfile(credentials, {
			avatar_url: bytesToDataUrl(image, extension),
		})
		return
	}
	await invoke('plugin:users|change_user_avatar', { userId, image, extension })
}

export async function delete_user_avatar(userId: string): Promise<void> {
	const credentials = await getActiveKumoCredentials()
	if (credentials) {
		if (!isOwnKumoAccount(credentials, userId)) return
		await updateKumoProfile(credentials, { avatar_url: null })
		return
	}
	await invoke('plugin:users|delete_user_avatar', { userId })
}

export async function block_user(userId: string): Promise<void> {
	if (await getActiveKumoCredentials()) return
	await invoke('plugin:users|block_user', { userId })
}

export async function unblock_user(userId: string): Promise<void> {
	if (await getActiveKumoCredentials()) return
	await invoke('plugin:users|unblock_user', { userId })
}

export async function get_blocked_users(): Promise<Labrinth.BlockedUsers.v3.BlockedUserId[]> {
	if (await getActiveKumoCredentials()) return []
	return await invoke<Labrinth.BlockedUsers.v3.BlockedUserId[]>('plugin:users|get_blocked_users')
}
