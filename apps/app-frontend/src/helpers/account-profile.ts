import { invoke } from '@tauri-apps/api/core'
import { watch } from 'vue'

import {
	clearPendingAccentColor,
	getPendingAccentColor,
	setAccentColor,
	useAccentColor,
} from '@/composables/use-accent-color.ts'
import { useAppSettings } from '@/composables/use-app-settings.ts'
import {
	type ColorTheme,
	type DarkTheme,
	isPreferredDarkTheme,
	THEME_OPTIONS,
	useTheme,
} from '@/composables/use-theme.ts'
import { get_default_user, users } from '@/helpers/auth'
import { get as getModrinthCredentials } from '@/helpers/mr_auth.ts'
import {
	add_offline_wardrobe_cape,
	add_offline_wardrobe_skin,
	equip_offline_wardrobe_cape,
	equip_offline_wardrobe_skin,
	get_offline_wardrobe,
	set_offline_wardrobe_variant,
} from '@/helpers/offline-wardrobe'
import { type AppSettings, get as getSettings, set as setSettings } from '@/helpers/settings'
import type { SkinModel } from '@/helpers/skins'

export interface AccountProfileIdentity {
	id: string
	name: string
	offline: boolean
}

interface AccountProfileSkinEntry {
	id: string
	texture: string
}

interface AccountProfileSkin {
	variant: SkinModel
	skin: AccountProfileSkinEntry | null
	cape: AccountProfileSkinEntry | null
}

interface AccountProfileAppearance {
	theme: ColorTheme
	preferred_dark_theme: DarkTheme
	accent_color: string
	advanced_rendering: boolean
}

type LauncherSettings = Pick<
	AppSettings,
	| 'memory'
	| 'extra_launch_args'
	| 'custom_env_vars'
	| 'hooks'
	| 'force_fullscreen'
	| 'game_resolution'
	| 'hide_on_process_start'
	| 'refocus_on_game_close'
>

type BehaviorSettings = Pick<
	AppSettings,
	| 'toggle_sidebar'
	| 'compact_instance_cards'
	| 'show_play_time'
	| 'hide_nametag_skins_page'
	| 'warn_on_unknown_modpacks'
	| 'skip_non_essential_warnings'
	| 'show_jump_in'
	| 'show_files_tab_in_instances'
	| 'show_worlds_tab_in_instances'
	| 'show_screenshots_tab_in_instances'
	| 'show_skin_selector_in_sidebar'
>

export interface AccountProfileSnapshot {
	version: 1
	updated_at: string
	account: AccountProfileIdentity
	appearance: Partial<AccountProfileAppearance>
	launcher: Partial<LauncherSettings>
	behavior: Partial<BehaviorSettings>
	skin: AccountProfileSkin | null
}

interface ImportedAccountProfile {
	account_key: string
	profile: AccountProfileSnapshot
}

const SAVE_DELAY_MS = 1500

function isColorTheme(value: unknown): value is ColorTheme {
	return typeof value === 'string' && (THEME_OPTIONS as readonly string[]).includes(value)
}

function isRecord(value: unknown): value is Record<string, unknown> {
	return typeof value === 'object' && value !== null && !Array.isArray(value)
}

function isPngDataUrl(value: unknown): value is string {
	return typeof value === 'string' && value.startsWith('data:image/png;base64,')
}

export async function currentAccountIdentity(): Promise<AccountProfileIdentity> {
	try {
		const defaultId = await get_default_user()
		if (defaultId) {
			const list = await users()
			const match = Array.isArray(list)
				? (list as { profile?: { id?: string; name?: string }; offline?: boolean }[]).find(
						(account) => account?.profile?.id === defaultId,
					)
				: undefined
			if (match?.profile?.id && match.profile.name) {
				return {
					id: match.profile.id,
					name: match.profile.name,
					offline: match.offline === true,
				}
			}
		}
	} catch {
		// fall through to the Modrinth account or the local profile
	}

	try {
		const credentials = await getModrinthCredentials()
		if (credentials?.user_id) {
			return { id: credentials.user_id, name: credentials.user_id, offline: false }
		}
	} catch {
		// signed out
	}

	return { id: 'local', name: 'Kumo app', offline: false }
}

async function captureOfflineSkin(username: string): Promise<AccountProfileSkin | null> {
	try {
		const wardrobe = await get_offline_wardrobe(username)
		const skin = wardrobe.skins.find((entry) => entry.id === wardrobe.equipped_skin) ?? null
		const cape = wardrobe.capes.find((entry) => entry.id === wardrobe.equipped_cape) ?? null

		if (!skin && !cape) {
			return { variant: 'CLASSIC', skin: null, cape: null }
		}

		return {
			variant: wardrobe.variant,
			skin: skin ? { id: skin.id, texture: skin.texture } : null,
			cape: cape ? { id: cape.id, texture: cape.texture } : null,
		}
	} catch {
		return null
	}
}

export async function captureAccountProfile(): Promise<AccountProfileSnapshot> {
	const identity = await currentAccountIdentity()
	const settings = await getSettings()
	const theme = useTheme()
	const accent = useAccentColor()

	return {
		version: 1,
		updated_at: new Date().toISOString(),
		account: identity,
		appearance: {
			theme: settings.theme,
			preferred_dark_theme: theme.preferredDark,
			accent_color: accent.color.value,
			advanced_rendering: theme.advancedRendering,
		},
		launcher: {
			memory: settings.memory,
			extra_launch_args: settings.extra_launch_args,
			custom_env_vars: settings.custom_env_vars,
			hooks: settings.hooks,
			force_fullscreen: settings.force_fullscreen,
			game_resolution: settings.game_resolution,
			hide_on_process_start: settings.hide_on_process_start,
			refocus_on_game_close: settings.refocus_on_game_close,
		},
		behavior: {
			toggle_sidebar: settings.toggle_sidebar,
			compact_instance_cards: settings.compact_instance_cards,
			show_play_time: settings.show_play_time,
			hide_nametag_skins_page: settings.hide_nametag_skins_page,
			warn_on_unknown_modpacks: settings.warn_on_unknown_modpacks,
			skip_non_essential_warnings: settings.skip_non_essential_warnings,
			show_jump_in: settings.show_jump_in,
			show_files_tab_in_instances: settings.show_files_tab_in_instances,
			show_worlds_tab_in_instances: settings.show_worlds_tab_in_instances,
			show_screenshots_tab_in_instances: settings.show_screenshots_tab_in_instances,
			show_skin_selector_in_sidebar: settings.show_skin_selector_in_sidebar,
		},
		skin: identity.offline ? await captureOfflineSkin(identity.name) : null,
	}
}

function syncReactiveBehavior(settings: AppSettings): void {
	const appSettings = useAppSettings()
	appSettings.refocusOnGameClose = settings.refocus_on_game_close
	appSettings.compactInstanceCards = settings.compact_instance_cards
	appSettings.showPlayTime = settings.show_play_time
	appSettings.warnOnUnknownModpacks = settings.warn_on_unknown_modpacks
	appSettings.skipNonEssentialWarnings = settings.skip_non_essential_warnings
	appSettings.toggleSidebar = settings.toggle_sidebar
	appSettings.hideNametagSkinsPage = settings.hide_nametag_skins_page
	appSettings.showJumpIn = settings.show_jump_in
	appSettings.showFilesTabInInstances = settings.show_files_tab_in_instances
	appSettings.showWorldsTabInInstances = settings.show_worlds_tab_in_instances
	appSettings.showScreenshotsTabInInstances = settings.show_screenshots_tab_in_instances
	appSettings.showSkinSelectorInSidebar = settings.show_skin_selector_in_sidebar
}

async function dataUrlToBytes(dataUrl: string): Promise<Uint8Array> {
	const response = await fetch(dataUrl)
	return new Uint8Array(await response.arrayBuffer())
}

function effectiveVariant(variant: SkinModel | undefined): 'CLASSIC' | 'SLIM' {
	return variant === 'SLIM' ? 'SLIM' : 'CLASSIC'
}

async function applyOfflineSkin(username: string, profile: AccountProfileSkin): Promise<void> {
	let wardrobe = await get_offline_wardrobe(username)

	if (profile.skin) {
		const localSkin = profile.skin.id
			? wardrobe.skins.find((entry) => entry.id === profile.skin?.id)
			: undefined

		if (localSkin) {
			if (wardrobe.equipped_skin !== localSkin.id) {
				wardrobe = await equip_offline_wardrobe_skin(username, localSkin.id)
			}
		} else if (isPngDataUrl(profile.skin.texture)) {
			wardrobe = await add_offline_wardrobe_skin(
				username,
				await dataUrlToBytes(profile.skin.texture),
				effectiveVariant(profile.variant),
			)
		}
	}

	if (profile.cape) {
		const localCape = profile.cape.id
			? wardrobe.capes.find((entry) => entry.id === profile.cape?.id)
			: undefined

		if (localCape) {
			if (wardrobe.equipped_cape !== localCape.id) {
				wardrobe = await equip_offline_wardrobe_cape(username, localCape.id)
			}
		} else if (isPngDataUrl(profile.cape.texture)) {
			wardrobe = await add_offline_wardrobe_cape(
				username,
				await dataUrlToBytes(profile.cape.texture),
			)
		}
	}

	const variant = effectiveVariant(profile.variant)
	if (wardrobe.variant !== variant && (profile.skin || profile.cape)) {
		await set_offline_wardrobe_variant(username, variant)
	}
}

interface ApplyAccountProfileOptions {
	identity?: AccountProfileIdentity
	seasonalWins?: boolean
}

export async function applyAccountProfile(
	snapshot: AccountProfileSnapshot,
	options: ApplyAccountProfileOptions = {},
): Promise<void> {
	const identity = options.identity ?? (await currentAccountIdentity())
	const theme = useTheme()
	const settings = await getSettings()
	const next: AppSettings = { ...settings }
	let settingsChanged = false

	const appearance = isRecord(snapshot.appearance) ? snapshot.appearance : {}
	const launcher = isRecord(snapshot.launcher) ? snapshot.launcher : {}
	const behavior = isRecord(snapshot.behavior) ? snapshot.behavior : {}

	if (isColorTheme(appearance.theme) && next.theme !== appearance.theme) {
		next.theme = appearance.theme
		settingsChanged = true
	}

	if (
		isRecord(launcher.memory) &&
		typeof launcher.memory.maximum === 'number' &&
		next.memory.maximum !== launcher.memory.maximum
	) {
		next.memory = { maximum: launcher.memory.maximum }
		settingsChanged = true
	}
	if (Array.isArray(launcher.extra_launch_args)) {
		next.extra_launch_args = launcher.extra_launch_args.map(String)
		settingsChanged = true
	}
	if (Array.isArray(launcher.custom_env_vars)) {
		next.custom_env_vars = launcher.custom_env_vars
			.filter((entry): entry is [string, string] => Array.isArray(entry) && entry.length === 2)
			.map(([key, value]) => [String(key), String(value)])
		settingsChanged = true
	}
	if (isRecord(launcher.hooks)) {
		const hook = (value: unknown) => (typeof value === 'string' ? value : undefined)
		next.hooks = {
			pre_launch: hook(launcher.hooks.pre_launch),
			wrapper: hook(launcher.hooks.wrapper),
			post_exit: hook(launcher.hooks.post_exit),
		}
		settingsChanged = true
	}
	if (typeof launcher.force_fullscreen === 'boolean') {
		next.force_fullscreen = launcher.force_fullscreen
		settingsChanged = true
	}
	if (
		Array.isArray(launcher.game_resolution) &&
		launcher.game_resolution.length === 2 &&
		launcher.game_resolution.every((value) => typeof value === 'number')
	) {
		next.game_resolution = [launcher.game_resolution[0], launcher.game_resolution[1]]
		settingsChanged = true
	}
	if (typeof launcher.hide_on_process_start === 'boolean') {
		next.hide_on_process_start = launcher.hide_on_process_start
		settingsChanged = true
	}
	if (typeof launcher.refocus_on_game_close === 'boolean') {
		next.refocus_on_game_close = launcher.refocus_on_game_close
		settingsChanged = true
	}

	const behaviorKeys = [
		'toggle_sidebar',
		'compact_instance_cards',
		'show_play_time',
		'hide_nametag_skins_page',
		'warn_on_unknown_modpacks',
		'skip_non_essential_warnings',
		'show_jump_in',
		'show_files_tab_in_instances',
		'show_worlds_tab_in_instances',
		'show_screenshots_tab_in_instances',
		'show_skin_selector_in_sidebar',
	] as const
	for (const key of behaviorKeys) {
		const value = behavior[key]
		if (typeof value === 'boolean') {
			next[key] = value
			settingsChanged = true
		}
	}

	if (settingsChanged) {
		await setSettings(next)
	}
	syncReactiveBehavior(next)

	const seasonal = theme.seasonalOverride
	if (isColorTheme(appearance.theme)) {
		const snapshotIsSeasonal = appearance.theme === seasonal
		if (!seasonal || options.seasonalWins === false || snapshotIsSeasonal) {
			if (seasonal && !snapshotIsSeasonal) {
				theme.dismissSeasonalTheme()
			}
			theme.preferred = appearance.theme
		}
	}
	if (isPreferredDarkTheme(appearance.preferred_dark_theme)) {
		theme.preferredDark = appearance.preferred_dark_theme
	}
	if (typeof appearance.advanced_rendering === 'boolean') {
		theme.advancedRendering = appearance.advanced_rendering
	}
	if (typeof appearance.accent_color === 'string') {
		setAccentColor(appearance.accent_color, true)
	}

	if (identity.offline && isRecord(snapshot.skin)) {
		await applyOfflineSkin(identity.name, snapshot.skin as AccountProfileSkin).catch((error) =>
			console.warn('Failed to restore offline skin', error),
		)
	}
}

let syncStarted = false
let saveTimer: ReturnType<typeof setTimeout> | undefined
let lastSavedContent: string | null = null

export function scheduleAccountProfileSave(): void {
	if (!syncStarted) return
	if (saveTimer) {
		clearTimeout(saveTimer)
	}
	saveTimer = setTimeout(() => {
		saveTimer = undefined
		void saveAccountProfileNow().catch((error) =>
			console.warn('Failed to save account settings', error),
		)
	}, SAVE_DELAY_MS)
}

export async function saveAccountProfileNow(): Promise<void> {
	const snapshot = await captureAccountProfile()
	const { updated_at: _updatedAt, ...content } = snapshot
	const serialized = JSON.stringify(content)

	if (serialized === lastSavedContent) {
		clearPendingAccentColor(snapshot.appearance.accent_color)
		return
	}

	await invoke('plugin:account-profile|account_profile_save', {
		accountKey: snapshot.account.id,
		profile: snapshot,
	})
	lastSavedContent = serialized
	clearPendingAccentColor(snapshot.appearance.accent_color)
}

export function startAccountProfileSync(): void {
	if (syncStarted) {
		return
	}
	syncStarted = true

	const theme = useTheme()
	const accent = useAccentColor()

	watch(
		() => [theme.preferred, theme.preferredDark, theme.advancedRendering],
		scheduleAccountProfileSave,
	)
	watch(accent.color, scheduleAccountProfileSave)
}

export async function restoreAccountProfileOnStartup(): Promise<void> {
	const pendingAccent = getPendingAccentColor()
	try {
		const identity = await currentAccountIdentity()
		const snapshot = await invoke<AccountProfileSnapshot | null>(
			'plugin:account-profile|account_profile_get',
			{ accountKey: identity.id },
		)
		if (snapshot) {
			await applyAccountProfile(snapshot, { identity, seasonalWins: true })
		}
		if (pendingAccent) setAccentColor(pendingAccent)
		await saveAccountProfileNow()
	} catch (error) {
		console.warn('Failed to restore account settings', error)
	}
}

export async function applyStoredAccountProfile(): Promise<boolean> {
	try {
		const identity = await currentAccountIdentity()
		const snapshot = await invoke<AccountProfileSnapshot | null>(
			'plugin:account-profile|account_profile_get',
			{ accountKey: identity.id },
		)
		if (snapshot) {
			await applyAccountProfile(snapshot, { identity, seasonalWins: true })
		}
		await saveAccountProfileNow()
		return snapshot !== null
	} catch (error) {
		console.warn('Failed to apply account settings', error)
		return false
	}
}

export async function accountProfileFilePath(): Promise<string | null> {
	try {
		return await invoke<string>('plugin:account-profile|account_profile_path')
	} catch {
		return null
	}
}

export async function exportCurrentAccountProfile(destination: string): Promise<boolean> {
	await saveAccountProfileNow()
	const identity = await currentAccountIdentity()
	return await invoke<boolean>('plugin:account-profile|account_profile_export', {
		accountKey: identity.id,
		path: destination,
	})
}

export async function importAccountProfile(source: string): Promise<AccountProfileSnapshot> {
	const imported = await invoke<ImportedAccountProfile>(
		'plugin:account-profile|account_profile_import',
		{ path: source },
	)
	const identity = await currentAccountIdentity()
	await applyAccountProfile(imported.profile, { identity, seasonalWins: false })
	lastSavedContent = null
	await saveAccountProfileNow()
	return imported.profile
}
