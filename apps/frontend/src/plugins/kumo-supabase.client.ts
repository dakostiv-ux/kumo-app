import { createClient, type User } from '@supabase/supabase-js'

import {
	profileFromUser,
	saveKumoProfile,
	useKumoAuthReady,
	useKumoAuthState,
} from '~/composables/kumo-auth'

export default defineNuxtPlugin(() => {
	const config = useRuntimeConfig()
	const url = String(config.public.supabaseUrl ?? '')
	const key = String(config.public.supabaseAnonKey ?? '')

	const account = useKumoAuthState()
	const ready = useKumoAuthReady()

	// Passwordless sign-in from the previous iteration must not linger.
	document.cookie = 'kumo_account=; Max-Age=0; path=/'

	if (!url || !key) {
		ready.value = true
		return
	}

	const supabase = createClient(url, key, {
		auth: {
			persistSession: true,
			autoRefreshToken: true,
			detectSessionInUrl: true,
		},
	})

	let syncVersion = 0

	async function syncSession(session: { user: User } | null) {
		const version = ++syncVersion
		const user = session?.user ?? null
		const base = profileFromUser(user)
		account.value = base
		ready.value = true
		if (!user || !base) return

		const resolved = await saveKumoProfile(supabase, user)
		if (version !== syncVersion) return
		account.value = resolved ?? base
	}

	supabase.auth
		.getSession()
		.then(({ data }) => syncSession(data.session))
		.catch(() => {
			account.value = null
			ready.value = true
		})

	supabase.auth.onAuthStateChange((_event, session) => {
		ready.value = true
		// Supabase recommends deferring other client calls out of this callback.
		setTimeout(() => void syncSession(session), 0)
	})

	return { provide: { supabase } }
})
