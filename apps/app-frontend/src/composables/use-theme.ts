import { prepareThemeColorTransition } from '@modrinth/ui'
import { computed, reactive, ref, watch } from 'vue'

export const THEME_OPTIONS = [
	'dark',
	'light',
	'oled',
	'retro',
	'halloween',
	'christmas',
	'system',
] as const
export const DARK_THEMES = ['dark', 'oled', 'retro', 'halloween'] as const
export const PREFERRED_DARK_THEMES = ['dark', 'oled', 'retro'] as const
export const SEASONAL_THEMES = ['halloween', 'christmas'] as const

export type ColorTheme = (typeof THEME_OPTIONS)[number]
export type DarkTheme = (typeof PREFERRED_DARK_THEMES)[number]
export type SeasonalTheme = (typeof SEASONAL_THEMES)[number]
type Theme = Exclude<ColorTheme, 'system'>
type NativeTheme = 'light' | 'dark'

const PREFERRED_THEME_KEY = 'modrinth-theme'
const PREFERRED_DARK_THEME_KEY = 'modrinth-preferred-dark-theme'
const SEASONAL_DISMISSED_KEY = 'kumo-seasonal-dismissed'

export function isDarkTheme(theme: string): theme is (typeof DARK_THEMES)[number] {
	return (DARK_THEMES as readonly string[]).includes(theme)
}

export function isPreferredDarkTheme(theme: string): theme is DarkTheme {
	return (PREFERRED_DARK_THEMES as readonly string[]).includes(theme)
}

export function isSeasonalTheme(theme: string): theme is SeasonalTheme {
	return (SEASONAL_THEMES as readonly string[]).includes(theme)
}

interface SeasonalWindow {
	theme: SeasonalTheme
	id: string
}

// Halloween runs Oct 15 - Nov 2, Christmas Dec 1 - Jan 15 (of the next year).
function getSeasonalWindow(date = new Date()): SeasonalWindow | null {
	const month = date.getMonth()
	const day = date.getDate()

	if (month === 11 || (month === 0 && day <= 15)) {
		const year = month === 0 ? date.getFullYear() - 1 : date.getFullYear()
		return { theme: 'christmas', id: `christmas-${year}` }
	}

	if ((month === 9 && day >= 15) || (month === 10 && day <= 2)) {
		return { theme: 'halloween', id: `halloween-${date.getFullYear()}` }
	}

	return null
}

function loadPreferredTheme(): ColorTheme {
	try {
		const stored = window.localStorage.getItem(PREFERRED_THEME_KEY)
		if (stored && (THEME_OPTIONS as readonly string[]).includes(stored)) {
			return stored as ColorTheme
		}
	} catch {
		// storage blocked or full
	}

	for (const option of THEME_OPTIONS) {
		if (option !== 'system' && document.documentElement.classList.contains(`${option}-mode`)) {
			return option
		}
	}

	return 'dark'
}

function loadPreferredDarkTheme(): DarkTheme {
	try {
		const stored = window.localStorage.getItem(PREFERRED_DARK_THEME_KEY)
		if (stored && isPreferredDarkTheme(stored)) {
			return stored
		}
	} catch {
		// storage blocked or full
	}

	return 'dark'
}

const preferred = ref<ColorTheme>(loadPreferredTheme())
const preferredDark = ref<DarkTheme>(loadPreferredDarkTheme())
const advancedRendering = ref(true)
const syncAcrossDevices = ref(false)
const seasonalOverride = ref<SeasonalTheme | null>(null)
const nativeThemeQuery = window.matchMedia('(prefers-color-scheme: dark)')
const native = ref<NativeTheme>(nativeThemeQuery.matches ? 'dark' : 'light')
const active = computed<Theme>(() => {
	if (preferred.value !== 'system') {
		return preferred.value
	}

	return native.value === 'light' ? 'light' : preferredDark.value
})

nativeThemeQuery.addEventListener('change', (event) => {
	native.value = event.matches ? 'dark' : 'light'
})

watch(preferred, (selectedTheme) => {
	if (isPreferredDarkTheme(selectedTheme)) {
		preferredDark.value = selectedTheme
	}
})

watch(
	preferred,
	(theme) => {
		// Seasonal auto-overrides are runtime-only; keep the user's real theme stored.
		if (theme === seasonalOverride.value) return

		try {
			window.localStorage.setItem(PREFERRED_THEME_KEY, theme)
		} catch {
			// storage blocked or full
		}
	},
	{ immediate: true },
)

watch(preferredDark, (theme) => {
	try {
		window.localStorage.setItem(PREFERRED_DARK_THEME_KEY, theme)
	} catch {
		// storage blocked or full
	}
})

watch(
	active,
	(theme, previousTheme) => {
		if (previousTheme && previousTheme !== theme) {
			prepareThemeColorTransition()
		}

		const html = document.documentElement
		for (const option of THEME_OPTIONS) {
			html.classList.remove(`${option}-mode`)
		}
		html.classList.add(`${theme}-mode`)
	},
	{ immediate: true },
)

function applySeasonalTheme(): void {
	const seasonalWindow = getSeasonalWindow()
	if (!seasonalWindow) return

	try {
		if (window.localStorage.getItem(SEASONAL_DISMISSED_KEY) === seasonalWindow.id) return
	} catch {
		// storage blocked or full
	}

	seasonalOverride.value = seasonalWindow.theme
	preferred.value = seasonalWindow.theme
}

function dismissSeasonalTheme(): void {
	seasonalOverride.value = null

	const seasonalWindow = getSeasonalWindow()
	if (!seasonalWindow) return

	try {
		window.localStorage.setItem(SEASONAL_DISMISSED_KEY, seasonalWindow.id)
	} catch {
		// storage blocked or full
	}
}

function applyAccountAppearance(appearance: { auto: boolean; theme: string }): void {
	seasonalOverride.value = null

	if (isPreferredDarkTheme(appearance.theme)) {
		preferredDark.value = appearance.theme
	}

	if (appearance.auto) {
		preferred.value = 'system'
		return
	}

	if ((THEME_OPTIONS as readonly string[]).includes(appearance.theme)) {
		preferred.value = appearance.theme as ColorTheme
	}
}

const theme = reactive({
	preferred,
	preferredDark,
	active,
	native,
	syncAcrossDevices,
	advancedRendering,
	seasonalOverride,
	options: THEME_OPTIONS,
	applyAccountAppearance,
	applySeasonalTheme,
	dismissSeasonalTheme,
})

export function useTheme() {
	return theme
}
