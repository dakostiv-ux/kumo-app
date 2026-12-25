import { findKumoProfileByExactUsername, getKumoCredentials } from './kumo-supabase'

type PlayerLookupResult =
	| { exists: false; reason: 'Гравця з таким нікнеймом не існує' }
	| { exists: true; source: 'kumo' | 'java'; id: string; username: string; avatarUrl: string | null }

type JavaProfile = { uuid: string; username: string }

const notFound = (): PlayerLookupResult => ({
	exists: false,
	reason: 'Гравця з таким нікнеймом не існує',
})

function isMatchingProfile(profile: unknown, username: string): profile is JavaProfile {
	if (!profile || typeof profile !== 'object') return false
	const { uuid, username: name } = profile as Partial<JavaProfile>
	return (
		typeof uuid === 'string' &&
		/^(?:[a-f\d]{32}|[a-f\d]{8}-[a-f\d]{4}-[a-f\d]{4}-[a-f\d]{4}-[a-f\d]{12})$/i.test(uuid) &&
		typeof name === 'string' &&
		name.toLowerCase() === username.toLowerCase()
	)
}

async function fetchJavaProfile(username: string): Promise<JavaProfile | null> {
	const encoded = encodeURIComponent(username)
	const controller = new AbortController()
	const timeout = setTimeout(() => controller.abort(), 8000)
	try {
		const response = await fetch(`https://api.ashcon.app/mojang/v2/user/${encoded}`, {
			signal: controller.signal,
		})
		if (response.ok) {
			const profile: unknown = await response.json()
			if (isMatchingProfile(profile, username)) return profile
		}
	} catch {
		return fetchPlayerDbProfile(username)
	} finally {
		clearTimeout(timeout)
	}
	return fetchPlayerDbProfile(username)
}

async function fetchPlayerDbProfile(username: string): Promise<JavaProfile | null> {
	const encoded = encodeURIComponent(username)
	const fallbackController = new AbortController()
	const fallbackTimeout = setTimeout(() => fallbackController.abort(), 8000)
	try {
		const response = await fetch(`https://playerdb.co/api/player/minecraft/${encoded}`, {
			signal: fallbackController.signal,
		})
		if (response.status === 404) return null
		if (!response.ok) throw new Error(`PlayerDB lookup failed (${response.status})`)
		const result = (await response.json()) as {
			success?: boolean
			code?: string
			data?: { player?: { id?: string; raw_id?: string; username?: string } }
		}
		if (!result.success) {
			if (result.code === 'minecraft.invalid_username' || result.code === 'minecraft.account_not_found') {
				return null
			}
			throw new Error('PlayerDB lookup failed')
		}
		const player = result.data?.player
		const profile = { uuid: player?.raw_id ?? player?.id, username: player?.username }
		if (!isMatchingProfile(profile, username)) throw new Error('Invalid PlayerDB profile')
		return profile
	} catch {
		return await fetchMojangProfile(username)
	} finally {
		clearTimeout(fallbackTimeout)
	}
}

async function fetchMojangProfile(username: string): Promise<JavaProfile | null> {
	const controller = new AbortController()
	const timeout = setTimeout(() => controller.abort(), 8000)
	try {
		const response = await fetch(
			`https://api.mojang.com/users/profiles/minecraft/${encodeURIComponent(username)}`,
			{ signal: controller.signal },
		)
		if (response.status === 404 || response.status === 204) return null
		if (!response.ok) throw new Error(`Mojang lookup failed (${response.status})`)
		const result = (await response.json()) as { id?: string; name?: string }
		const profile = { uuid: result.id, username: result.name }
		if (!isMatchingProfile(profile, username)) throw new Error('Invalid Mojang profile')
		return profile
	} finally {
		clearTimeout(timeout)
	}
}

export async function verifyPlayerForFriend(username: string): Promise<PlayerLookupResult> {
	const value = username.trim()
	if (!/^[\p{L}\p{M}\p{N}_.-]+$/u.test(value)) return notFound()

	const credentials = await getKumoCredentials()
	const profile = await findKumoProfileByExactUsername(value, credentials?.session)
	if (profile) {
		return {
			exists: true,
			source: 'kumo',
			id: profile.id,
			username: profile.username,
			avatarUrl: profile.avatar_url ?? null,
		}
	}

	if (!/^[a-zA-Z0-9_]{1,16}$/.test(value)) return notFound()
	const javaProfile = await fetchJavaProfile(value)
	if (!javaProfile) return notFound()
	return {
		exists: true,
		source: 'java',
		id: javaProfile.uuid,
		username: javaProfile.username,
		avatarUrl: `https://mc-heads.net/${encodeURIComponent(javaProfile.username)}/64`,
	}
}
