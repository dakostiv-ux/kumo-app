import { computed, ref, watch } from 'vue'

import { isDarkTheme, isSeasonalTheme, useTheme } from './use-theme.ts'

export const ACCENT_COLOR_STORAGE_KEY = 'kumo-accent-color'
const ACCENT_COLOR_VERSION_KEY = 'kumo-accent-color-version'
const ACCENT_COLOR_VERSION = '2'
export const DEFAULT_ACCENT_COLOR = '#2563eb'

export const ACCENT_COLOR_PRESETS = [
	{ id: 'blue', color: '#2563eb' },
	{ id: 'graphite', color: '#64748b' },
	{ id: 'purple', color: '#8b5cf6' },
	{ id: 'red', color: '#ef4444' },
	{ id: 'emerald', color: '#10b981' },
] as const

const HEX_COLOR_PATTERN = /^#(?:[0-9a-fA-F]{3}|[0-9a-fA-F]{6})$/

function loadAccentColor(): string {
	try {
		const version = window.localStorage.getItem(ACCENT_COLOR_VERSION_KEY)
		if (version !== ACCENT_COLOR_VERSION) {
			// Migrate existing installs to the blue accent once.
			window.localStorage.setItem(ACCENT_COLOR_VERSION_KEY, ACCENT_COLOR_VERSION)
			window.localStorage.removeItem(ACCENT_COLOR_STORAGE_KEY)
			return DEFAULT_ACCENT_COLOR
		}

		const stored = window.localStorage.getItem(ACCENT_COLOR_STORAGE_KEY)
		if (stored && HEX_COLOR_PATTERN.test(stored)) {
			return stored.toLowerCase()
		}
	} catch {
		// storage blocked or full
	}
	return DEFAULT_ACCENT_COLOR
}

function hexToRgb(hex: string): { r: number; g: number; b: number } {
	const value = hex.replace('#', '')
	const full =
		value.length === 3
			? value
					.split('')
					.map((c) => c + c)
					.join('')
			: value
	return {
		r: parseInt(full.slice(0, 2), 16),
		g: parseInt(full.slice(2, 4), 16),
		b: parseInt(full.slice(4, 6), 16),
	}
}

function mix(hex: string, target: { r: number; g: number; b: number }, amount: number) {
	const { r, g, b } = hexToRgb(hex)
	const mixChannel = (channel: number, targetChannel: number) =>
		Math.round(channel + (targetChannel - channel) * amount)
	return {
		r: mixChannel(r, target.r),
		g: mixChannel(g, target.g),
		b: mixChannel(b, target.b),
	}
}

const WHITE = { r: 255, g: 255, b: 255 }
const BLACK = { r: 0, g: 0, b: 0 }

function cssRgb({ r, g, b }: { r: number; g: number; b: number }, alpha?: number): string {
	return alpha === undefined ? `rgb(${r}, ${g}, ${b})` : `rgba(${r}, ${g}, ${b}, ${alpha})`
}

function applyAccentColor(color: string, dark: boolean) {
	const root = document.documentElement.style
	const light = mix(color, WHITE, 0.4)

	root.setProperty('--color-brand', color)
	root.setProperty('--color-brand-highlight', cssRgb(hexToRgb(color), 0.25))
	root.setProperty('--color-brand-shadow', cssRgb(hexToRgb(color), 0.7))
	root.setProperty(
		'--loading-bar-gradient',
		`linear-gradient(to right, ${color} 0%, ${cssRgb(light)} 100%)`,
	)

	if (dark) {
		const deep = mix(color, BLACK, 0.88)
		const deepAlt = mix(color, BLACK, 0.8)
		root.setProperty(
			'--brand-gradient-bg',
			`linear-gradient(0deg, ${cssRgb(hexToRgb(color), 0.2)} 0%, ${cssRgb(hexToRgb(color), 0.1)} 100%)`,
		)
		root.setProperty(
			'--brand-gradient-strong-bg',
			`linear-gradient(270deg, ${cssRgb(deep)} 10%, ${cssRgb(deepAlt)} 100%)`,
		)
		root.setProperty('--brand-gradient-border', cssRgb(light, 0.16))
	} else {
		const pale = mix(color, WHITE, 0.8)
		const paleBorder = mix(color, BLACK, 0.6)
		root.setProperty(
			'--brand-gradient-bg',
			`linear-gradient(0deg, ${cssRgb(hexToRgb(color), 0.175)} 0%, ${cssRgb(light, 0.125)} 100%)`,
		)
		root.setProperty(
			'--brand-gradient-strong-bg',
			`linear-gradient(270deg, ${cssRgb(hexToRgb(color), 0.175)} 0%, ${cssRgb(light, 0.12)} 100%)`,
		)
		root.setProperty('--brand-gradient-border', cssRgb(paleBorder, 0.15))
		root.setProperty(
			'--brand-gradient-fade-out-color',
			`linear-gradient(to bottom, rgba(255, 255, 255, 0), ${cssRgb(pale)} 70%)`,
		)
	}
}

const ACCENT_STYLE_PROPERTIES = [
	'--color-brand',
	'--color-brand-highlight',
	'--color-brand-shadow',
	'--loading-bar-gradient',
	'--brand-gradient-bg',
	'--brand-gradient-strong-bg',
	'--brand-gradient-border',
	'--brand-gradient-fade-out-color',
] as const

// Seasonal themes ship their own holiday palette, so the inline accent must not win.
function clearAccentOverrides() {
	const root = document.documentElement.style
	for (const property of ACCENT_STYLE_PROPERTIES) {
		root.removeProperty(property)
	}
}

const accentColor = ref(loadAccentColor())
const theme = useTheme()

watch(
	[accentColor, () => theme.active],
	([color, activeTheme]) => {
		if (isSeasonalTheme(activeTheme)) {
			clearAccentOverrides()
			return
		}
		applyAccentColor(color, isDarkTheme(activeTheme))
	},
	{ immediate: true },
)

watch(accentColor, (color) => {
	try {
		window.localStorage.setItem(ACCENT_COLOR_STORAGE_KEY, color)
	} catch {
		// storage blocked or full
	}
})

export function setAccentColor(color: string): void {
	if (HEX_COLOR_PATTERN.test(color)) {
		accentColor.value = color.toLowerCase()
	}
}

export function useAccentColor() {
	return {
		color: computed(() => accentColor.value),
		presets: ACCENT_COLOR_PRESETS,
		set: setAccentColor,
	}
}
