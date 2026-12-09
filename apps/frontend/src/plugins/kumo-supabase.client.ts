import { createClient } from '@supabase/supabase-js'

import { profileFromUser, useKumoAuthReady, useKumoAuthState } from '~/composables/kumo-auth'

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

	supabase.auth
		.getSession()
		.then(({ data }) => {
			account.value = profileFromUser(data.session?.user)
		})
		.finally(() => {
			ready.value = true
		})

	supabase.auth.onAuthStateChange((_event, session) => {
		account.value = profileFromUser(session?.user)
		ready.value = true
	})

	return { provide: { supabase } }
})
