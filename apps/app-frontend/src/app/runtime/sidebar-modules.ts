import { ref, watch } from 'vue'
import type { Router, RouteLocationNormalized } from 'vue-router'

import { setFriendsModuleEnabled } from '@/platform/app-lib/friends/commands'

const storageKey = 'kumo_sidebar_modules'

export type SidebarModule = 'skins' | 'screenshots' | 'friends'
type SidebarModules = Record<SidebarModule, boolean>

const defaults: SidebarModules = { skins: true, screenshots: true, friends: true }

function parseModules(value: string | null): SidebarModules {
	try {
		const parsed = JSON.parse(value ?? '{}') as Partial<SidebarModules> | null
		return {
			skins: typeof parsed?.skins === 'boolean' ? parsed.skins : defaults.skins,
			screenshots: typeof parsed?.screenshots === 'boolean' ? parsed.screenshots : defaults.screenshots,
			friends: typeof parsed?.friends === 'boolean' ? parsed.friends : defaults.friends,
		}
	} catch {
		return { ...defaults }
	}
}

function readModules(): SidebarModules {
	try {
		return parseModules(localStorage.getItem(storageKey))
	} catch {
		return { ...defaults }
	}
}

export const sidebarModules = ref<SidebarModules>(readModules())

export function setSidebarModule(module: SidebarModule, enabled: boolean): void {
	sidebarModules.value = { ...sidebarModules.value, [module]: enabled }
}

export function sidebarModuleForRoute(route: Pick<RouteLocationNormalized, 'path' | 'name'>): SidebarModule | undefined {
	if (route.path === '/skins' || route.path === '/skins/') return 'skins'
	if (route.path === '/friends' || route.path === '/friends/') return 'friends'
	if (route.path === '/screenshots' || route.path === '/screenshots/' || route.name === 'InstanceScreenshots') {
		return 'screenshots'
	}
	return undefined
}

export function installSidebarModules(router: Router): void {
	router.beforeEach((to) => {
		const module = sidebarModuleForRoute(to)
		if (module && !sidebarModules.value[module]) return { path: '/', query: {}, hash: '' }
	})

	window.addEventListener('storage', (event) => {
		if (event.key === storageKey || event.key === null) sidebarModules.value = readModules()
	})

	let nativeSync = Promise.resolve()
	watch(
		sidebarModules,
		(modules, previous) => {
			try {
				localStorage.setItem(storageKey, JSON.stringify(modules))
			} catch (error) {
				console.error('Could not save sidebar modules', error)
			}
			if (!previous || modules.friends !== previous.friends) {
				nativeSync = nativeSync
					.then(() => setFriendsModuleEnabled(modules.friends))
					.catch((error) => console.error('Could not update the friends module', error))
			}
			const current = router.currentRoute.value
			const module = sidebarModuleForRoute(current)
			if (module && !modules[module]) void router.replace('/')
		},
		{ immediate: true, flush: 'sync' },
	)
}
