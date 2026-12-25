import type { Labrinth } from '@modrinth/api-client'

import type { ModrinthCredentials } from '@/helpers/mr_auth'

const SUPABASE_JWT_PREFIX = 'eyJ'
export const STEVE_HEAD = 'data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAgAAAAICAYAAADED76LAAAAwElEQVR4nGM0VhH8z8DAwMDDxgKi4ODLrz8MP379YWD6+OU7XABZEqSBg42FgYWdjZUhw96CQUJMlIGFi5fhz7fPDN9//mb4+PEDw8xDJxkYZyd7/ufnF2DgZGcF6wZJwgBIERNIMrR3GcP8I9pwnStOG4DFQHJwE0DgwLnrYNrBSBNhwtdv3xievnnKMH/zdgZeJlYwnrF6I1js2YcPDCws7P8Z3n7+zfDzxy+GS49vg2l2DjaGT19/M/BxszIAAPg3V9LYwx5AAAAAElFTkSuQmCC'

const avatarChecks = new Map<string, Promise<string>>()

export function resolveKumoAvatar(url?: string | null): Promise<string> {
	const source = url?.trim()
	if (!source) return Promise.resolve(STEVE_HEAD)
	let check = avatarChecks.get(source)
	if (!check) {
		check = new Promise<string>((resolve) => {
			const image = new Image()
			const finish = (result: string) => {
				window.clearTimeout(timer)
				image.onload = null
				image.onerror = null
				resolve(result)
			}
			const timer = window.setTimeout(() => finish(STEVE_HEAD), 3000)
			image.onload = () => finish(source)
			image.onerror = () => finish(STEVE_HEAD)
			image.src = source
		})
		avatarChecks.set(source, check)
	}
	return check
}

export function isSupabaseJwt(token: string | null | undefined): boolean {
	return typeof token === 'string' && token.startsWith(SUPABASE_JWT_PREFIX)
}

function decodeJwtPayload(token: string): Record<string, unknown> | null {
	const payload = token.split('.')[1]
	if (!payload) return null
	try {
		const normalized = payload.replace(/-/g, '+').replace(/_/g, '/')
		const padded = normalized.padEnd(Math.ceil(normalized.length / 4) * 4, '=')
		const decoded = atob(padded)
		const bytes = Uint8Array.from(decoded, (char) => char.charCodeAt(0))
		return JSON.parse(new TextDecoder().decode(bytes)) as Record<string, unknown>
	} catch {
		return null
	}
}

function metadataString(metadata: unknown, keys: string[]): string | undefined {
	if (!metadata || typeof metadata !== 'object') return undefined
	const record = metadata as Record<string, unknown>
	for (const key of keys) {
		const value = record[key]
		if (typeof value === 'string' && value.trim()) return value.trim()
	}
	return undefined
}

export function userFromCredentials(creds: ModrinthCredentials): Labrinth.Users.v2.User {
	const claims = isSupabaseJwt(creds.session) ? decodeJwtPayload(creds.session) : null
	const metadata = claims?.user_metadata
	const rawClaimEmail = claims?.email
	const claimEmail =
		typeof rawClaimEmail === 'string' && rawClaimEmail ? rawClaimEmail : undefined
	const email = creds.email ?? claimEmail
	const username =
		creds.username ??
		metadataString(metadata, ['nickname', 'minecraft_name', 'user_name', 'name', 'full_name']) ??
		email?.split('@')[0] ??
		creds.user_id
	const avatarUrl =
		metadataString(metadata, ['avatar_url', 'picture']) ??
		creds.avatar_url ??
		''
	const createdAt =
		typeof claims?.created_at === 'string' && claims.created_at
			? claims.created_at
			: typeof claims?.iat === 'number'
				? new Date(claims.iat * 1000).toISOString()
				: undefined

	return {
		id: creds.user_id,
		username,
		avatar_url: avatarUrl,
		created: createdAt ?? '',
		role: 'developer',
		badges: 0,
	}
}
