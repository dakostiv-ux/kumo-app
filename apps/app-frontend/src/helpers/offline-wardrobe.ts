import { invoke } from '@tauri-apps/api/core'

import type { SkinModel } from '@/helpers/skins'

export interface OfflineWardrobeSkin {
	id: string
	texture: string
}

export interface OfflineWardrobeCape {
	id: string
	texture: string
}

export interface SkinSearchResult {
	id: string
	name: string
	texture: string
	variant: SkinModel
	source: string
}

export interface OfflineWardrobe {
	skins: OfflineWardrobeSkin[]
	capes: OfflineWardrobeCape[]
	equipped_skin: string | null
	equipped_cape: string | null
	variant: SkinModel
}

export function get_offline_wardrobe(username: string): Promise<OfflineWardrobe> {
	return invoke('plugin:minecraft-skins|get_offline_wardrobe', { username })
}

export function add_offline_wardrobe_skin(
	username: string,
	textureBlob: Uint8Array,
	variant: SkinModel,
): Promise<OfflineWardrobe> {
	return invoke('plugin:minecraft-skins|add_offline_wardrobe_skin', {
		username,
		textureBlob,
		variant,
	})
}

export function equip_offline_wardrobe_skin(
	username: string,
	id: string,
): Promise<OfflineWardrobe> {
	return invoke('plugin:minecraft-skins|equip_offline_wardrobe_skin', { username, id })
}

export function remove_offline_wardrobe_skin(
	username: string,
	id: string,
): Promise<OfflineWardrobe> {
	return invoke('plugin:minecraft-skins|remove_offline_wardrobe_skin', { username, id })
}

export function add_offline_wardrobe_cape(
	username: string,
	textureBlob: Uint8Array,
): Promise<OfflineWardrobe> {
	return invoke('plugin:minecraft-skins|add_offline_wardrobe_cape', {
		username,
		textureBlob,
	})
}

export function equip_offline_wardrobe_cape(
	username: string,
	id: string | null,
): Promise<OfflineWardrobe> {
	return invoke('plugin:minecraft-skins|equip_offline_wardrobe_cape', { username, id })
}

export function remove_offline_wardrobe_cape(
	username: string,
	id: string,
): Promise<OfflineWardrobe> {
	return invoke('plugin:minecraft-skins|remove_offline_wardrobe_cape', { username, id })
}

export function set_offline_wardrobe_variant(
	username: string,
	variant: SkinModel,
): Promise<OfflineWardrobe> {
	return invoke('plugin:minecraft-skins|set_offline_wardrobe_variant', {
		username,
		variant,
	})
}

/** Searches NameMC / Mojang for a skin by nickname, link or skin id. */
export function search_skins(query: string): Promise<SkinSearchResult[]> {
	return invoke('plugin:minecraft-skins|search_skins', { query })
}

/** Crops the head (and hat overlay) out of a skin texture data URL. */
export async function skin_head_data_url(texture: string): Promise<string> {
	const image = new Image()
	image.src = texture
	await image.decode()

	const canvas = document.createElement('canvas')
	canvas.width = 64
	canvas.height = 64

	const context = canvas.getContext('2d')
	if (!context) {
		throw new Error('Failed to create canvas rendering context.')
	}

	context.imageSmoothingEnabled = false
	context.drawImage(image, 8, 8, 8, 8, 0, 0, 64, 64)
	context.drawImage(image, 40, 8, 8, 8, 0, 0, 64, 64)

	return canvas.toDataURL('image/png')
}
