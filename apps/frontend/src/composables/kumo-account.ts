import type { Ref } from 'vue'

export interface KumoAccount {
	id: string
	name: string
	createdAt: string
}

export const KUMO_ACCOUNT_COOKIE = 'kumo_account'
export const KUMO_NICKNAME_PATTERN = /^[A-Za-z0-9_]{3,16}$/

export function isValidKumoNickname(name: string): boolean {
	return KUMO_NICKNAME_PATTERN.test(name.trim())
}

export function kumoAvatarUrl(name: string): string {
	return `https://mc-heads.net/avatar/${encodeURIComponent(name.trim())}/64`
}

const cookieOptions = () => {
	const config = useRuntimeConfig()
	return {
		maxAge: 60 * 60 * 24 * 365,
		sameSite: 'lax' as const,
		path: '/',
		secure: Boolean(config.public.cookieSecure),
	}
}

function readStoredAccount(): KumoAccount | null {
	const cookie = useCookie<KumoAccount | null>(KUMO_ACCOUNT_COOKIE, cookieOptions())
	const value = cookie.value
	if (!value || typeof value !== 'object') {
		return null
	}
	const name = typeof value.name === 'string' ? value.name.trim() : ''
	if (!isValidKumoNickname(name) || typeof value.id !== 'string' || !value.id) {
		return null
	}
	return {
		id: value.id,
		name,
		createdAt: typeof value.createdAt === 'string' ? value.createdAt : new Date().toISOString(),
	}
}

export const useKumoAccountState = () =>
	useState<KumoAccount | null>('kumo-account', readStoredAccount)

export function useKumoAccount(): {
	account: Ref<KumoAccount | null>
	avatarUrl: Ref<string | null>
	signIn: (name: string) => KumoAccount
	signOut: () => void
} {
	const account = useKumoAccountState()
	const avatarUrl = computed(() => (account.value ? kumoAvatarUrl(account.value.name) : null))

	function signIn(name: string): KumoAccount {
		const trimmed = name.trim()
		const existing =
			account.value && account.value.name.toLowerCase() === trimmed.toLowerCase()
				? account.value
				: null
		const next: KumoAccount = existing ?? {
			id: crypto.randomUUID(),
			name: trimmed,
			createdAt: new Date().toISOString(),
		}
		account.value = next
		const cookie = useCookie<KumoAccount | null>(KUMO_ACCOUNT_COOKIE, cookieOptions())
		cookie.value = next
		return next
	}

	function signOut(): void {
		account.value = null
		const cookie = useCookie<KumoAccount | null>(KUMO_ACCOUNT_COOKIE, cookieOptions())
		cookie.value = null
	}

	return { account, avatarUrl, signIn, signOut }
}
