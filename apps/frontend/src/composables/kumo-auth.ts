import type { SupabaseClient, User } from '@supabase/supabase-js'

export const KUMO_NICKNAME_PATTERN = /^[A-Za-z0-9_]{3,16}$/

export interface KumoProfile {
	id: string
	nickname: string
	email: string | null
	createdAt: string | null
	avatarUrl: string
}

declare module '#app' {
	interface NuxtApp {
		$supabase?: SupabaseClient
	}
}

export const KUMO_LAUNCHER_PORT_STORAGE_KEY = 'kumo-launcher-port'
const KUMO_LAUNCHER_NONCE_STORAGE_KEY = 'kumo-launcher-nonce'

type KumoProfileRow = {
	id: string
	username: string | null
	minecraft_username: string | null
	avatar_url: string | null
}

const KUMO_PROFILE_COLUMNS = 'id,username,minecraft_username,avatar_url'

function firstQueryValue(value: unknown): string | null {
	const raw = Array.isArray(value) ? value[0] : value
	return typeof raw === 'string' && raw.trim() ? raw.trim() : null
}

function isValidPort(port: number): boolean {
	return Number.isInteger(port) && port > 0 && port < 65536
}

export function kumoLauncherPortFromQuery(query?: Record<string, unknown>): number | null {
	const raw = firstQueryValue(query?.port)
	if (!raw) return null
	const port = Number(raw)
	return isValidPort(port) ? port : null
}

export function isKumoLauncherQuery(query?: Record<string, unknown>): boolean {
	if (!query) return false
	if (kumoLauncherPortFromQuery(query) !== null) return true
	if (firstQueryValue(query.source)?.toLowerCase() === 'launcher') return true
	const launcher = firstQueryValue(query.launcher)?.toLowerCase()
	return launcher != null && launcher !== 'false' && launcher !== '0'
}

export function storedKumoLauncherPort(): number | null {
	if (!import.meta.client) return null
	const raw = localStorage.getItem(KUMO_LAUNCHER_PORT_STORAGE_KEY)
	if (!raw) return null
	const port = Number(raw)
	return isValidPort(port) ? port : null
}

export function rememberKumoLauncherPort(query?: Record<string, unknown>): number | null {
	if (!import.meta.client) return null
	const port = kumoLauncherPortFromQuery(query)
	if (port !== null) {
		const previousPort = localStorage.getItem(KUMO_LAUNCHER_PORT_STORAGE_KEY)
		localStorage.setItem(KUMO_LAUNCHER_PORT_STORAGE_KEY, String(port))
		const nonce = firstQueryValue(query?.nonce)
		if (nonce) localStorage.setItem(KUMO_LAUNCHER_NONCE_STORAGE_KEY, nonce)
		else if (previousPort !== String(port)) localStorage.removeItem(KUMO_LAUNCHER_NONCE_STORAGE_KEY)
		return port
	}
	return storedKumoLauncherPort()
}

export function clearKumoLauncherPort() {
	if (!import.meta.client) return
	localStorage.removeItem(KUMO_LAUNCHER_PORT_STORAGE_KEY)
	localStorage.removeItem(KUMO_LAUNCHER_NONCE_STORAGE_KEY)
}

export function kumoLauncherCallbackUrl(
	port: number,
	accessToken: string,
	refreshToken?: string | null,
): string {
	const params = new URLSearchParams({
		code: accessToken,
		access_token: accessToken,
	})
	if (refreshToken) params.set('refresh_token', refreshToken)
	if (import.meta.client) {
		const nonce = localStorage.getItem(KUMO_LAUNCHER_NONCE_STORAGE_KEY)
		if (nonce) params.set('nonce', nonce)
	}
	return `http://127.0.0.1:${port}/callback?${params.toString()}`
}

export async function redirectToKumoLauncher(
	supabase: SupabaseClient | null | undefined,
	port: number | null,
): Promise<boolean> {
	if (!import.meta.client || !supabase || port === null) return false
	const { data } = await supabase.auth.getSession()
	const accessToken = data.session?.access_token ?? ''
	if (!accessToken) return false
	const callback = kumoLauncherCallbackUrl(
		port,
		accessToken,
		data.session?.refresh_token,
	)
	clearKumoLauncherPort()
	window.location.href = callback
	return true
}

type KumoProfileError = { code?: string; status?: number; message?: string } | null | undefined

function isMissingProfileTable(error: KumoProfileError): boolean {
	return error?.code === 'PGRST205' || error?.code === '42P01' || error?.status === 404
}

function isMissingProfileColumn(error: KumoProfileError): boolean {
	return error?.code === 'PGRST204' || error?.code === '42703'
}

function isDuplicateProfileUsername(error: KumoProfileError): boolean {
	return error?.code === '23505' || /duplicate key/i.test(error?.message ?? '')
}

function mergeProfile(base: KumoProfile, row: KumoProfileRow): KumoProfile {
	const username = row.username?.trim() || row.minecraft_username?.trim()
	return {
		...base,
		nickname: username || base.nickname,
		avatarUrl: row.avatar_url?.trim() || base.avatarUrl,
	}
}

export async function saveKumoProfile(
	supabase: SupabaseClient | null | undefined,
	user: User | null | undefined,
): Promise<KumoProfile | null> {
	const base = profileFromUser(user)
	if (!supabase || !user || !base) return base
	const client = supabase
	const profileUser = user
	try {
		const baseUsername = base.nickname.trim() || 'player'
		const { data: existing } = await client
			.from('profiles')
			.select(KUMO_PROFILE_COLUMNS)
			.eq('id', profileUser.id)
			.maybeSingle()
		const row = existing as KumoProfileRow | null
		const avatarUrl = row ? row.avatar_url : base.avatarUrl || null

		const runUpsert = (payload: {
			id: string
			username: string
			avatar_url: string | null
			minecraft_username?: string
		}) =>
			client
				.from('profiles')
				.upsert(payload, { onConflict: 'id' })
				.select(KUMO_PROFILE_COLUMNS)
				.maybeSingle()

		const upsertWithFallback = async (username: string) => {
			let result = await runUpsert({
				id: profileUser.id,
				username,
				minecraft_username: row?.minecraft_username ?? username,
				avatar_url: avatarUrl,
			})
			if (isMissingProfileColumn(result.error)) {
				result = await runUpsert({ id: profileUser.id, username, avatar_url: avatarUrl })
			}
			return result
		}

		let { data, error } = await upsertWithFallback(row?.username?.trim() || baseUsername)
		if (isDuplicateProfileUsername(error)) {
			const suffix = profileUser.id.replace(/-/g, '').slice(0, 4)
			const uniqueUsername = `${baseUsername.slice(0, 20)}_${suffix}`
			const retry = await upsertWithFallback(uniqueUsername)
			data = retry.data
			error = retry.error
		}

		if (isMissingProfileTable(error)) return base
		if (data) return mergeProfile(base, data as KumoProfileRow)

		const { data: current } = await client
			.from('profiles')
			.select(KUMO_PROFILE_COLUMNS)
			.eq('id', profileUser.id)
			.maybeSingle()
		if (current) return mergeProfile(base, current as KumoProfileRow)
	} catch {
		// Profile persistence is best effort; auth metadata still provides a usable profile.
	}
	return base
}

export function isValidKumoNickname(name: string): boolean {
	return KUMO_NICKNAME_PATTERN.test(name.trim())
}

export function profileFromUser(user: User | null | undefined): KumoProfile | null {
	if (!user) {
		return null
	}
	const metadata = user.user_metadata ?? {}
	const nickname = String(
		metadata.nickname ??
			metadata.minecraft_name ??
			metadata.user_name ??
			metadata.preferred_username ??
			metadata.full_name ??
			metadata.name ??
			user.email?.split('@')[0] ??
			'player',
	)
	const metadataAvatar = [metadata.avatar_url, metadata.picture].find(
		(value): value is string => typeof value === 'string' && value.trim().length > 0,
	)
	return {
		id: user.id,
		nickname,
		email: user.email ?? null,
		createdAt: user.created_at ?? null,
		avatarUrl: metadataAvatar?.trim() ?? '',
	}
}

export function kumoAuthConfigured(): boolean {
	const config = useRuntimeConfig()
	return Boolean(
		String(config.public.supabaseUrl ?? '') && String(config.public.supabaseAnonKey ?? ''),
	)
}

export function useKumoAuthState() {
	return useState<KumoProfile | null>('kumo-account', () => null)
}

export function useKumoAuthReady() {
	return useState<boolean>('kumo-account-ready', () => false)
}

export function useKumoSession() {
	const nuxtApp = useNuxtApp()
	return {
		profile: useKumoAuthState(),
		ready: useKumoAuthReady(),
		supabase: nuxtApp.$supabase ?? null,
		configured: kumoAuthConfigured(),
	}
}

export function kumoCallbackUrl(path = '/auth/callback'): string {
	const config = useRuntimeConfig()
	if (import.meta.client && !config.public.production) {
		return new URL(path, window.location.origin).toString()
	}
	const base = String(config.public.siteUrl ?? '').trim()
	if (base) {
		return new URL(path, base.endsWith('/') ? base : `${base}/`).toString()
	}
	if (import.meta.client) {
		return new URL(path, window.location.origin).toString()
	}
	return path
}
