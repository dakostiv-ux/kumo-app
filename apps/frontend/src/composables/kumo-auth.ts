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

export function isValidKumoNickname(name: string): boolean {
	return KUMO_NICKNAME_PATTERN.test(name.trim())
}

export function kumoAvatarUrl(name: string): string {
	return `https://mc-heads.net/avatar/${encodeURIComponent(name.trim() || 'steve')}/64`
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
			user.email?.split('@')[0] ??
			'player',
	)
	return {
		id: user.id,
		nickname,
		email: user.email ?? null,
		createdAt: user.created_at ?? null,
		avatarUrl: kumoAvatarUrl(nickname),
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
