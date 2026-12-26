import type { Labrinth } from '@modrinth/api-client'
import { createClient, type SupabaseClient } from '@supabase/supabase-js'

import { config } from '@/config'
import type { ModrinthCredentials } from '@/helpers/mr_auth'
import { get as getStoredCredentials } from '@/helpers/mr_auth'

import { isSupabaseJwt, userFromCredentials } from './kumo-credentials'

const PROFILE_COLUMNS = 'id,username,minecraft_username,avatar_url,created_at'
const FRIENDSHIP_COLUMNS = 'id,user_id,friend_id,status,created_at'
const UUID_PATTERN = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i

export type KumoProfileRow = {
	id: string
	username: string
	minecraft_username?: string | null
	avatar_url?: string | null
	created_at?: string | null
}

export type KumoFriendshipRow = {
	id: string
	user_id: string
	friend_id: string
	status: string
	created_at: string
}

export type KumoFriendEntry = {
	friendshipId: string
	userId: string
	username: string
	minecraftUsername: string | null
	avatarUrl: string
	status: string
	incoming: boolean
	outgoing: boolean
	createdAt: string
	profile: KumoProfileRow | null
}

type JwtExpiredError = Error & { isJwtExpired?: boolean }

class KumoRestError extends Error {
	status: number
	code?: string

	constructor(message: string, status: number, code?: string) {
		super(message)
		this.name = 'KumoRestError'
		this.status = status
		this.code = code
	}
}

let cachedSupabase: SupabaseClient | null = null
let bearerClient: { token: string; client: SupabaseClient } | null = null
let sessionSourceToken: string | null = null

function getBearerClient(token: string): SupabaseClient {
	if (bearerClient?.token !== token) {
		bearerClient = {
			token,
			client: createClient(config.supabaseUrl, config.supabaseAnonKey, {
				auth: { persistSession: false, autoRefreshToken: false, detectSessionInUrl: false },
				global: { headers: { Authorization: `Bearer ${token}` } },
			}),
		}
	}
	return bearerClient.client
}

export function getSupabaseClient(): SupabaseClient {
	if (!cachedSupabase) {
		cachedSupabase = createClient(config.supabaseUrl, config.supabaseAnonKey, {
			auth: {
				persistSession: false,
				autoRefreshToken: true,
				detectSessionInUrl: false,
			},
		})
	}
	return cachedSupabase
}

function isTokenExpired(token: string): boolean {
	try {
		const payload = JSON.parse(atob(token.split('.')[1].replace(/-/g, '+').replace(/_/g, '/')))
		if (payload.exp && typeof payload.exp === 'number') {
			return payload.exp * 1000 < Date.now()
		}
	} catch {
		// ignore
	}
	return false
}

function makeJwtExpiredError(): JwtExpiredError {
	const err = new Error('JWT expired') as JwtExpiredError
	err.isJwtExpired = true
	return err
}

export async function ensureSupabaseSession(
	token?: string | null,
	providedRefreshToken?: string | null,
): Promise<SupabaseClient> {
	const supabase = getSupabaseClient()
	let refreshToken = providedRefreshToken?.trim() || null
	if (!token) return supabase

	if (token && isSupabaseJwt(token)) {
		if (providedRefreshToken === undefined) {
			try {
				const creds = await getStoredCredentials()
				if (creds && creds.session === token) {
					refreshToken = creds.refresh_token?.trim() || null
				}
			} catch {
				// The access token can still be used without stored credentials.
			}
		}
		if (!refreshToken) return getBearerClient(token)

		if (sessionSourceToken !== token) {
			const { error } = await supabase.auth.setSession({
				access_token: token,
				refresh_token: refreshToken,
			})
			if (error) throw makeJwtExpiredError()
			sessionSourceToken = token
		}
	}

	const { data, error } = await supabase.auth.getSession()
	if (error || !data.session || isTokenExpired(data.session.access_token)) {
		const { data: refreshed, error: refreshError } = await supabase.auth.refreshSession()
		if (refreshError || !refreshed.session) {
			throw makeJwtExpiredError()
		}
	}

	return supabase
}

export async function ensureSessionWithCredentials(
	credentials: ModrinthCredentials,
): Promise<SupabaseClient> {
	return await ensureSupabaseSession(credentials.session, credentials.refresh_token ?? null)
}

export async function getKumoCredentials(): Promise<ModrinthCredentials | null> {
	try {
		const credentials = await getStoredCredentials()
		return credentials && isSupabaseJwt(credentials.session) ? credentials : null
	} catch {
		return null
	}
}

export async function findKumoProfileByExactUsername(
	username: string,
	token?: string | null,
	signal?: AbortSignal,
): Promise<KumoProfileRow | null> {
	const value = username.trim()
	if (!value) return null
	const supabase = await ensureSupabaseSession(token)
	const pattern = value.replace(/[\\%_]/g, '\\$&')
	signal?.throwIfAborted()
	let query = supabase.from('profiles').select(PROFILE_COLUMNS).ilike('username', pattern).limit(20)
	if (signal) query = query.abortSignal(signal)
	const { data, error } = await query
	if (error) throw new Error(error.message)
	return ((data as KumoProfileRow[] | null) ?? []).find(
		(profile) => profile.username.toLowerCase() === value.toLowerCase(),
	) ?? null
}

export async function fetchKumoProfile(
	identifier: string,
	token?: string | null,
): Promise<KumoProfileRow | null> {
	const value = identifier.trim()
	if (!value) return null
	try {
		const supabase = await ensureSupabaseSession(token)
		let query = supabase.from('profiles').select(PROFILE_COLUMNS).limit(1)
		if (UUID_PATTERN.test(value)) {
			query = query.eq('id', value)
		} else {
			query = query.or(`username.ilike.%${value}%,minecraft_username.ilike.%${value}%`)
		}
		const { data, error } = await query.maybeSingle()
		if (error && error.code !== 'PGRST116') {
			if (error.message?.includes('JWT expired') || error.code === 'PGRST301') {
				throw makeJwtExpiredError()
			}
			return null
		}
		return (data as KumoProfileRow) ?? null
	} catch (error) {
		if ((error as JwtExpiredError)?.isJwtExpired || (error as Error).message.includes('JWT expired')) {
			throw error
		}
		return null
	}
}

export async function fetchKumoProfilesByIds(
	ids: string[],
	token?: string | null,
	signal?: AbortSignal,
): Promise<KumoProfileRow[]> {
	const unique = [...new Set(ids.filter((id) => UUID_PATTERN.test(id)))]
	if (unique.length === 0) return []
	const supabase = await ensureSupabaseSession(token)
	signal?.throwIfAborted()
	let query = supabase.from('profiles').select(PROFILE_COLUMNS).in('id', unique)
	if (signal) query = query.abortSignal(signal)
	const { data, error } = await query
	if (error) {
		if (error.message?.includes('JWT expired') || error.code === 'PGRST301') {
			throw makeJwtExpiredError()
		}
		throw new Error(error.message)
	}
	return (data as KumoProfileRow[]) ?? []
}

export async function searchKumoProfiles(
	queryStr: string,
	token?: string | null,
	limit = 8,
): Promise<KumoProfileRow[]> {
	const sanitized = queryStr.trim().replace(/[^A-Za-z0-9_]/g, '')
	if (!sanitized) return []
	const supabase = await ensureSupabaseSession(token)
	const pattern = `%${sanitized}%`
	const { data, error } = await supabase
		.from('profiles')
		.select(PROFILE_COLUMNS)
		.or(`username.ilike.${pattern},minecraft_username.ilike.${pattern}`)
		.order('username', { ascending: true })
		.limit(limit)
	if (error) {
		if (error.message?.includes('JWT expired')) {
			throw makeJwtExpiredError()
		}
		throw new Error(error.message)
	}
	return (data as KumoProfileRow[]) ?? []
}

function profileUsername(profile: KumoProfileRow | null, fallback: string): string {
	return (
		profile?.username?.trim() ||
		profile?.minecraft_username?.trim() ||
		fallback.trim() ||
		'player'
	)
}

function profileAvatar(profile: KumoProfileRow | null): string {
	return profile?.avatar_url?.trim() || ''
}

export function kumoUserFromProfile(
	profile: KumoProfileRow,
	fallback?: Partial<Labrinth.Users.v2.User>,
): Labrinth.Users.v2.User {
	const username = profileUsername(profile, fallback?.username ?? profile.id)
	const avatarUrl = profile.avatar_url?.trim() || fallback?.avatar_url || ''
	return {
		id: profile.id,
		username,
		name: fallback?.name,
		avatar_url: avatarUrl,
		bio: fallback?.bio,
		created: profile.created_at ?? fallback?.created ?? '',
		role: 'developer',
		badges: 0,
		email: fallback?.email,
	}
}

export function kumoProfileToUser(
	profile: KumoProfileRow,
	fallback?: Partial<Labrinth.Users.v2.User>,
): Labrinth.Users.v3.User {
	return {
		...kumoUserFromProfile(profile, fallback),
		campaigns: { pride_26: null },
	}
}

export function asV3User(user: Labrinth.Users.v2.User): Labrinth.Users.v3.User {
	const existing = user as Partial<Labrinth.Users.v3.User>
	return {
		...user,
		campaigns: existing.campaigns ?? { pride_26: null },
	}
}

export async function ensureKumoProfile(
	credentials: ModrinthCredentials,
): Promise<KumoProfileRow | null> {
	const supabase = await ensureSessionWithCredentials(credentials)
	const existing = await fetchKumoProfile(credentials.user_id, credentials.session)
	const fallback = userFromCredentials(credentials)
	const authUser = await supabase.auth.getUser(credentials.session).then(
		({ data }) => data.user,
		() => null,
	)
	const metadata = authUser?.user_metadata
	const metadataAvatar = [metadata?.avatar_url, metadata?.picture].find(
		(value): value is string => typeof value === 'string' && value.trim().length > 0,
	)
	const username = existing?.username?.trim() || fallback.username
	const body = {
		id: credentials.user_id,
		username,
		avatar_url: metadataAvatar?.trim() || fallback.avatar_url?.trim() || existing?.avatar_url || null,
	}
	const { data, error } = await supabase
		.from('profiles')
		.upsert(body, { onConflict: 'id' })
		.select(PROFILE_COLUMNS)
		.maybeSingle()
	if (data) return data as KumoProfileRow
	if (error?.code === '23505') return existing
	if (error && error.message?.includes('JWT expired')) {
		throw makeJwtExpiredError()
	}
	return existing
}

export async function hydrateKumoUser(
	credentials: ModrinthCredentials,
): Promise<Labrinth.Users.v2.User> {
	const fallback = userFromCredentials(credentials)
	try {
		const profile = await ensureKumoProfile(credentials)
		const user = profile ? kumoUserFromProfile(profile, fallback) : fallback
		return user
	} catch (error) {
		if ((error as JwtExpiredError)?.isJwtExpired || (error as Error).message.includes('JWT expired')) {
			throw error
		}
		return fallback
	}
}

export type KumoFriendshipsResult = {
	available: boolean
	entries: KumoFriendEntry[]
}

export async function loadKumoFriendEntries(
	credentials: ModrinthCredentials,
	signal?: AbortSignal,
): Promise<KumoFriendshipsResult> {
	const supabase = await ensureSessionWithCredentials(credentials)
	signal?.throwIfAborted()
	let query = supabase
		.from('friendships')
		.select(FRIENDSHIP_COLUMNS)
		.or(`user_id.eq.${credentials.user_id},friend_id.eq.${credentials.user_id}`)
		.order('created_at', { ascending: false })
	if (signal) query = query.abortSignal(signal)
	const { data, error } = await query

	if (error) {
		if (error.message?.includes('JWT expired') || error.code === 'PGRST301') {
			throw makeJwtExpiredError()
		}
		if (error.code === 'PGRST205' || error.code === '42P01' || error.status === 404) {
			return { available: false, entries: [] }
		}
		throw new KumoRestError(error.message, error.status ?? 400, error.code)
	}

	const rows = (data as KumoFriendshipRow[]) ?? []
	if (rows.length === 0) return { available: true, entries: [] }

	const otherIds = rows.map((row) =>
		row.user_id === credentials.user_id ? row.friend_id : row.user_id,
	)
	const profiles = await fetchKumoProfilesByIds(otherIds, credentials.session, signal)
	const profilesById = new Map(profiles.map((profile) => [profile.id, profile]))

	return {
		available: true,
		entries: rows.map((row) => {
			const otherId =
				row.user_id === credentials.user_id ? row.friend_id : row.user_id
			const profile = profilesById.get(otherId) ?? null
			const username = profileUsername(profile, otherId)
			const status = row.status || 'pending'
			return {
				friendshipId: row.id,
				userId: otherId,
				username,
				minecraftUsername: profile?.minecraft_username ?? null,
				avatarUrl: profileAvatar(profile),
				status,
				incoming: row.friend_id === credentials.user_id && status !== 'accepted',
				outgoing: row.user_id === credentials.user_id && status !== 'accepted',
				createdAt: row.created_at,
				profile,
			}
		}),
	}
}

export async function fetchKumoFriendEntries(
	credentials: ModrinthCredentials,
): Promise<KumoFriendEntry[]> {
	const result = await loadKumoFriendEntries(credentials)
	if (!result.available) throw new Error('Kumo friendships are not available')
	return result.entries
}

export async function sendKumoFriendRequest(
	credentials: ModrinthCredentials,
	targetId: string,
): Promise<void> {
	const supabase = await ensureSessionWithCredentials(credentials)
	if (targetId === credentials.user_id) {
		throw new Error('Cannot add yourself as a friend')
	}
	const { error } = await supabase.from('friendships').insert({
		user_id: credentials.user_id,
		friend_id: targetId,
		status: 'pending',
	})
	if (error) {
		if (error.code === '23505') return
		if (error.message?.includes('JWT expired')) {
			throw makeJwtExpiredError()
		}
		throw new Error(error.message)
	}
}

export async function sendKumoFriendRequestByIdentifier(
	identifier: string,
	credentials?: ModrinthCredentials | null,
): Promise<void> {
	const active = credentials ?? (await getKumoCredentials())
	if (!active) throw new Error('Not signed in to a Kumo account')
	const target = await fetchKumoProfile(identifier, active.session)
	if (!target) throw new Error('User not found')
	await sendKumoFriendRequest(active, target.id)
}

export async function acceptKumoFriendship(
	credentials: ModrinthCredentials,
	friendshipId: string,
): Promise<void> {
	const supabase = await ensureSessionWithCredentials(credentials)
	const { error } = await supabase
		.from('friendships')
		.update({ status: 'accepted' })
		.eq('id', friendshipId)
	if (error) {
		if (error.message?.includes('JWT expired')) {
			throw makeJwtExpiredError()
		}
		throw new Error(error.message)
	}
}

export async function deleteKumoFriendship(
	credentials: ModrinthCredentials,
	friendshipId: string,
): Promise<void> {
	const supabase = await ensureSessionWithCredentials(credentials)
	const { error } = await supabase.from('friendships').delete().eq('id', friendshipId)
	if (error) {
		if (error.message?.includes('JWT expired')) {
			throw makeJwtExpiredError()
		}
		throw new Error(error.message)
	}
}

export async function removeKumoFriend(
	otherUserId: string,
	credentials?: ModrinthCredentials | null,
): Promise<void> {
	const active = credentials ?? (await getKumoCredentials())
	if (!active) throw new Error('Not signed in to a Kumo account')
	let targetId = otherUserId
	if (!UUID_PATTERN.test(targetId)) {
		const profile = await fetchKumoProfile(targetId, active.session)
		if (profile) targetId = profile.id
	}
	const entries = await fetchKumoFriendEntries(active)
	const matches = entries.filter((entry) => entry.userId === targetId)
	if (matches.length === 0) return
	await Promise.all(
		matches.map((entry) => deleteKumoFriendship(active, entry.friendshipId)),
	)
}

export async function updateKumoProfile(
	credentials: ModrinthCredentials,
	patch: Partial<Pick<KumoProfileRow, 'username' | 'minecraft_username'>> & {
		avatar_url?: string | null
	},
): Promise<KumoProfileRow | null> {
	const supabase = await ensureSessionWithCredentials(credentials)
	const { data, error } = await supabase
		.from('profiles')
		.update(patch)
		.eq('id', credentials.user_id)
		.select(PROFILE_COLUMNS)
		.maybeSingle()
	if (error) {
		if (error.message?.includes('JWT expired')) {
			throw makeJwtExpiredError()
		}
		throw new Error(error.message)
	}
	return (data as KumoProfileRow) ?? null
}
