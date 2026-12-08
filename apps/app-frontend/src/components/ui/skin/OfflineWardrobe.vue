<template>
	<div class="offline-skin-layout box-border grow p-4">
		<div class="sticky top-6 self-start p-2 pt-0">
			<h1 class="m-0 flex items-center gap-2 text-2xl font-bold">
				{{ formatMessage(appMessages.skinSelectorLabel) }}
			</h1>

			<div
				class="ml-5 mt-4 flex h-[calc(80vh-6rem)] items-center justify-center max-[700px]:h-[calc(50vh-4rem)]"
			>
				<SpinnerIcon v-if="isLoading" class="size-8 animate-spin text-secondary" />
				<SkinPreviewRenderer
					v-else
					:texture-src="previewTexture"
					:cape-src="equippedCape?.texture"
					:variant="previewVariant"
					:nametag="nametag"
					:ears-enabled="false"
					:initial-rotation="Math.PI / 8"
					:animation-config="animationConfig"
				/>
			</div>

			<div class="mt-3 flex flex-wrap items-center justify-center gap-2">
				<div
					class="flex items-center gap-1 rounded-full border border-solid border-surface-5 bg-surface-3 p-1 text-sm font-medium"
				>
					<button
						type="button"
						class="rounded-full px-4 py-1.5 transition-colors"
						:class="
							!walking
								? 'bg-brand text-[var(--color-accent-contrast)]'
								: 'text-secondary hover:text-primary'
						"
						@click="walking = false"
					>
						{{ formatMessage(messages.animationIdle) }}
					</button>
					<button
						type="button"
						class="rounded-full px-4 py-1.5 transition-colors"
						:class="
							walking
								? 'bg-brand text-[var(--color-accent-contrast)]'
								: 'text-secondary hover:text-primary'
						"
						@click="walking = true"
					>
						{{ formatMessage(messages.animationWalk) }}
					</button>
				</div>

				<div
					class="flex items-center gap-1 rounded-full border border-solid border-surface-5 bg-surface-3 p-1 text-sm font-medium"
				>
					<button
						type="button"
						class="rounded-full px-4 py-1.5 transition-colors"
						:class="
							selectedModel === 'CLASSIC'
								? 'bg-brand text-[var(--color-accent-contrast)]'
								: 'text-secondary hover:text-primary'
						"
						@click="selectModel('CLASSIC')"
					>
						{{ formatMessage(messages.modelClassic) }}
					</button>
					<button
						type="button"
						class="rounded-full px-4 py-1.5 transition-colors"
						:class="
							selectedModel === 'SLIM'
								? 'bg-brand text-[var(--color-accent-contrast)]'
								: 'text-secondary hover:text-primary'
						"
						@click="selectModel('SLIM')"
					>
						{{ formatMessage(messages.modelSlim) }}
					</button>
				</div>
			</div>
		</div>

		<div class="flex flex-col gap-6 pt-2">
			<section class="flex flex-col gap-3">
				<div class="flex flex-wrap items-center justify-between gap-3">
					<h2 class="m-0 text-lg font-semibold leading-6 text-contrast">
						{{ formatMessage(messages.savedSkinsTitle) }}
					</h2>

					<form
						class="flex min-w-0 flex-1 flex-wrap items-center justify-end gap-2"
						@submit.prevent="runSearch"
					>
						<Input
							v-model="searchQuery"
							type="text"
							:icon="SearchIcon"
							:placeholder="formatMessage(messages.searchPlaceholder)"
							:disabled="isSearching"
							clearable
							wrapper-class="min-w-[12rem] flex-1 max-w-[22rem]"
							@keydown.enter.prevent="runSearch"
						/>
						<Button
							type="outlined"
							:disabled="isSearching || !searchQuery.trim()"
							@click="runSearch"
						>
							<SpinnerIcon v-if="isSearching" class="animate-spin" />
							<SearchIcon v-else />
							{{ formatMessage(messages.searchButton) }}
						</Button>
					</form>
				</div>

				<div
					class="grid gap-3"
					style="grid-template-columns: repeat(auto-fill, minmax(120px, 1fr))"
				>
					<SkinLikeTextButton
						class="aspect-[31/40] w-full rounded-[20px]"
						:tooltip="formatMessage(messages.addSkin)"
						:disabled="isBusy"
						@click="skinFileInput?.click()"
					>
						<template #icon>
							<SpinnerIcon v-if="isAddingSkin" class="animate-spin" />
							<PlusIcon v-else />
						</template>
						{{ formatMessage(messages.addSkin) }}
					</SkinLikeTextButton>

					<div
						v-for="skin in wardrobe?.skins ?? []"
						:key="skin.id"
						class="relative aspect-[31/40] w-full min-w-0"
					>
						<BakedSkinButton
							class="h-full w-full min-w-0 box-border rounded-[20px]"
							:skin="toSkin(skin)"
							:capes="[]"
							:selected="skin.id === wardrobe?.equipped_skin"
							:disabled="isBusy"
							@select="equipSkin(skin.id)"
						>
							<template #overlay-buttons>
								<IconButton
									v-tooltip="formatMessage(messages.removeSkin)"
									type="colored"
									color="red"
									:label="formatMessage(messages.removeSkin)"
									class="pointer-events-auto"
									@click.stop="removeSkin(skin.id)"
								>
									<TrashIcon />
								</IconButton>
							</template>
						</BakedSkinButton>
					</div>
				</div>

				<div v-if="hasSearched" class="flex flex-col gap-3">
					<h3 class="m-0 text-base font-semibold leading-6 text-contrast">
						{{ formatMessage(messages.searchResults) }}
					</h3>
					<p
						v-if="searchResults.length === 0 && !isSearching"
						class="m-0 text-sm leading-5 text-secondary"
					>
						{{ formatMessage(messages.searchEmpty) }}
					</p>
					<div
						v-else
						class="grid gap-3"
						style="grid-template-columns: repeat(auto-fill, minmax(120px, 1fr))"
					>
						<div
							v-for="result in searchResults"
							:key="result.id"
							class="flex min-w-0 flex-col items-center gap-1"
						>
							<BakedSkinButton
								class="aspect-[31/40] w-full min-w-0 box-border rounded-[20px]"
								:skin="toSearchSkin(result)"
								:capes="[]"
								:selected="false"
								:disabled="isBusy"
								@select="useSearchResult(result)"
							/>
							<span class="w-full truncate text-center text-xs text-secondary">
								{{ result.name }}
							</span>
						</div>
					</div>
				</div>
			</section>

			<section class="flex flex-col gap-3">
				<h2 class="m-0 text-lg font-semibold leading-6 text-contrast">
					{{ formatMessage(messages.capesTitle) }}
				</h2>

				<div class="flex flex-wrap items-end gap-3">
					<CapeLikeTextButton
						:tooltip="formatMessage(messages.addCape)"
						:highlighted="false"
						@click="capeFileInput?.click()"
					>
						<template #icon>
							<SpinnerIcon v-if="isAddingCape" class="animate-spin" />
							<PlusIcon v-else />
						</template>
						{{ formatMessage(messages.addCape) }}
					</CapeLikeTextButton>

					<CapeLikeTextButton
						:tooltip="formatMessage(messages.noCape)"
						:highlighted="!wardrobe?.equipped_cape"
						@click="clearCape"
					>
						<template #icon>
							<BanIcon />
						</template>
						{{ formatMessage(messages.noCape) }}
					</CapeLikeTextButton>

					<div v-for="cape in wardrobe?.capes ?? []" :key="cape.id" class="group relative">
						<CapeButton
							:id="cape.id"
							:name="undefined"
							:texture="cape.texture"
							:selected="cape.id === wardrobe?.equipped_cape"
							@select="equipCape(cape.id)"
						/>
						<IconButton
							v-tooltip="formatMessage(messages.removeCape)"
							type="quiet"
							color="red"
							:label="formatMessage(messages.removeCape)"
							class="absolute -right-2 -top-2 z-10 size-6 opacity-0 transition-opacity group-hover:opacity-100"
							@click.stop="removeCape(cape.id)"
						>
							<TrashIcon class="size-3" />
						</IconButton>
					</div>
				</div>
			</section>

			<div
				class="flex items-start gap-3 rounded-[20px] border border-solid border-surface-5 bg-surface-2 p-4"
			>
				<InfoIcon class="size-6 shrink-0 text-blue" />
				<p class="m-0 text-sm leading-5 text-primary">
					{{ formatMessage(messages.customSkinLoaderHint) }}
				</p>
			</div>
		</div>

		<input
			ref="skinFileInput"
			type="file"
			accept="image/png"
			class="hidden"
			@change="onSkinFileSelected"
		/>
		<input
			ref="capeFileInput"
			type="file"
			accept="image/png"
			class="hidden"
			@change="onCapeFileSelected"
		/>
	</div>
</template>

<script setup lang="ts">
import { BanIcon, InfoIcon, PlusIcon, SearchIcon, SpinnerIcon, TrashIcon } from '@modrinth/assets'
import {
	Button,
	CapeButton,
	CapeLikeTextButton,
	defineMessages,
	IconButton,
	injectNotificationManager,
	Input,
	SkinLikeTextButton,
	SkinPreviewRenderer,
	useVIntl,
} from '@modrinth/ui'
import { computed, onMounted, ref, useTemplateRef, watch } from 'vue'

import SteveSkinTexture from '@/assets/skins/steve.png'
import BakedSkinButton from '@/components/ui/skin/BakedSkinButton.vue'
import type {
	OfflineWardrobe,
	OfflineWardrobeSkin,
	SkinSearchResult,
} from '@/helpers/offline-wardrobe'
import {
	add_offline_wardrobe_cape,
	add_offline_wardrobe_skin,
	equip_offline_wardrobe_cape,
	equip_offline_wardrobe_skin,
	get_offline_wardrobe,
	remove_offline_wardrobe_cape,
	remove_offline_wardrobe_skin,
	search_skins,
	set_offline_wardrobe_variant,
} from '@/helpers/offline-wardrobe'
import type { Skin, SkinModel } from '@/helpers/skins'
import { appMessages } from '@/utils/app-messages'

const props = defineProps<{
	username: string
	nametag?: string
}>()

const emit = defineEmits<{
	updated: []
}>()

const messages = defineMessages({
	savedSkinsTitle: {
		id: 'app.skins.offline.saved-skins',
		defaultMessage: 'Saved skins',
	},
	addSkin: {
		id: 'app.skins.offline.add-skin',
		defaultMessage: 'Add skin',
	},
	removeSkin: {
		id: 'app.skins.offline.remove-skin',
		defaultMessage: 'Remove skin',
	},
	capesTitle: {
		id: 'app.skins.offline.capes-title',
		defaultMessage: 'Capes',
	},
	addCape: {
		id: 'app.skins.offline.add-cape',
		defaultMessage: 'Add cape',
	},
	noCape: {
		id: 'app.skins.offline.no-cape',
		defaultMessage: 'No cape',
	},
	removeCape: {
		id: 'app.skins.offline.remove-cape',
		defaultMessage: 'Remove cape',
	},
	animationIdle: {
		id: 'app.skins.offline.animation-idle',
		defaultMessage: 'Standing',
	},
	animationWalk: {
		id: 'app.skins.offline.animation-walk',
		defaultMessage: 'Walking',
	},
	modelClassic: {
		id: 'app.skins.offline.model-classic',
		defaultMessage: 'Classic',
	},
	modelSlim: {
		id: 'app.skins.offline.model-slim',
		defaultMessage: 'Slim',
	},
	customSkinLoaderHint: {
		id: 'app.skins.offline.custom-skin-loader-hint',
		defaultMessage:
			'To see your local skin and cape in-game, install the CustomSkinLoader mod in your instance. Kumo app will apply them automatically before launch.',
	},
	skinUpdatedTitle: {
		id: 'app.skins.offline.skin-updated',
		defaultMessage: 'Skin updated',
	},
	capeUpdatedTitle: {
		id: 'app.skins.offline.cape-updated',
		defaultMessage: 'Cape updated',
	},
	invalidFileTitle: {
		id: 'app.skins.offline.invalid-file-title',
		defaultMessage: 'Unsupported file',
	},
	invalidFileText: {
		id: 'app.skins.offline.invalid-file-text',
		defaultMessage: 'Please choose a PNG image.',
	},
	searchPlaceholder: {
		id: 'app.skins.offline.search-placeholder',
		defaultMessage: 'Player nickname or NameMC link',
	},
	searchButton: {
		id: 'app.skins.offline.search-button',
		defaultMessage: 'Search',
	},
	searchResults: {
		id: 'app.skins.offline.search-results',
		defaultMessage: 'Search results',
	},
	searchEmpty: {
		id: 'app.skins.offline.search-empty',
		defaultMessage: 'No skins found. Check the nickname or NameMC link and try again.',
	},
})

const WALK_ANIMATION = 'walk'

const { formatMessage } = useVIntl()
const { addNotification, handleError } = injectNotificationManager()

const wardrobe = ref<OfflineWardrobe | null>(null)
const isLoading = ref(true)
const isAddingSkin = ref(false)
const isAddingCape = ref(false)
const isBusy = computed(() => isAddingSkin.value || isAddingCape.value)
const walking = ref(false)

const searchQuery = ref('')
const searchResults = ref<SkinSearchResult[]>([])
const hasSearched = ref(false)
const isSearching = ref(false)

const skinFileInput = useTemplateRef<HTMLInputElement>('skinFileInput')
const capeFileInput = useTemplateRef<HTMLInputElement>('capeFileInput')

const selectedModel = computed<SkinModel>(() =>
	wardrobe.value?.variant === 'SLIM' ? 'SLIM' : 'CLASSIC',
)
const previewVariant = computed<'CLASSIC' | 'SLIM'>(() =>
	selectedModel.value === 'SLIM' ? 'SLIM' : 'CLASSIC',
)
const equippedSkin = computed(() =>
	wardrobe.value?.skins.find((skin) => skin.id === wardrobe.value?.equipped_skin),
)
const equippedCape = computed(() =>
	wardrobe.value?.capes.find((cape) => cape.id === wardrobe.value?.equipped_cape),
)
const previewTexture = computed(() => equippedSkin.value?.texture ?? SteveSkinTexture)

const animationConfig = computed(() =>
	walking.value
		? {
				baseAnimation: WALK_ANIMATION,
				randomAnimations: [] as string[],
				transitionDuration: 0.25,
			}
		: {
				baseAnimation: 'idle',
				randomAnimations: ['idle_sub_1', 'idle_sub_2', 'idle_sub_3'],
				randomAnimationInterval: 8000,
				transitionDuration: 0.2,
			},
)

function toSkin(skin: OfflineWardrobeSkin): Skin {
	return {
		texture_key: skin.id,
		texture: skin.texture,
		variant: previewVariant.value,
		source: 'custom',
		is_equipped: skin.id === wardrobe.value?.equipped_skin,
	}
}

function toSearchSkin(result: SkinSearchResult): Skin {
	return {
		texture_key: `search:${result.id}`,
		texture: result.texture,
		variant: result.variant,
		source: 'custom_external',
		is_equipped: false,
	}
}

let loadRequest = 0

async function loadWardrobe() {
	const request = ++loadRequest
	isLoading.value = true

	try {
		const result = await get_offline_wardrobe(props.username)
		if (request === loadRequest) {
			wardrobe.value = result
		}
	} catch (error) {
		if (request === loadRequest) {
			wardrobe.value = null
			handleError(error as Error)
		}
	} finally {
		if (request === loadRequest) {
			isLoading.value = false
		}
	}
}

function pngFileFromInput(input: HTMLInputElement | null | undefined) {
	const file = input?.files?.[0]
	if (input) {
		input.value = ''
	}
	if (!file) {
		return null
	}
	if (file.type !== 'image/png' && !file.name.toLowerCase().endsWith('.png')) {
		addNotification({
			type: 'error',
			title: formatMessage(messages.invalidFileTitle),
			text: formatMessage(messages.invalidFileText),
		})
		return null
	}
	return file
}

async function onSkinFileSelected(event: Event) {
	const file = pngFileFromInput(event.target as HTMLInputElement)
	if (!file) {
		return
	}

	isAddingSkin.value = true
	try {
		wardrobe.value = await add_offline_wardrobe_skin(
			props.username,
			new Uint8Array(await file.arrayBuffer()),
			previewVariant.value,
		)
		addNotification({ type: 'success', title: formatMessage(messages.skinUpdatedTitle) })
		emit('updated')
	} catch (error) {
		handleError(error as Error)
	} finally {
		isAddingSkin.value = false
	}
}

async function onCapeFileSelected(event: Event) {
	const file = pngFileFromInput(event.target as HTMLInputElement)
	if (!file) {
		return
	}

	isAddingCape.value = true
	try {
		wardrobe.value = await add_offline_wardrobe_cape(
			props.username,
			new Uint8Array(await file.arrayBuffer()),
		)
		addNotification({ type: 'success', title: formatMessage(messages.capeUpdatedTitle) })
		emit('updated')
	} catch (error) {
		handleError(error as Error)
	} finally {
		isAddingCape.value = false
	}
}

async function equipSkin(id: string) {
	if (wardrobe.value?.equipped_skin === id) {
		return
	}

	try {
		wardrobe.value = await equip_offline_wardrobe_skin(props.username, id)
		emit('updated')
	} catch (error) {
		handleError(error as Error)
	}
}

async function removeSkin(id: string) {
	try {
		wardrobe.value = await remove_offline_wardrobe_skin(props.username, id)
		emit('updated')
	} catch (error) {
		handleError(error as Error)
	}
}

async function equipCape(id: string) {
	if (wardrobe.value?.equipped_cape === id) {
		return
	}

	try {
		wardrobe.value = await equip_offline_wardrobe_cape(props.username, id)
		emit('updated')
	} catch (error) {
		handleError(error as Error)
	}
}

async function clearCape() {
	if (!wardrobe.value?.equipped_cape) {
		return
	}

	try {
		wardrobe.value = await equip_offline_wardrobe_cape(props.username, null)
		emit('updated')
	} catch (error) {
		handleError(error as Error)
	}
}

async function removeCape(id: string) {
	try {
		wardrobe.value = await remove_offline_wardrobe_cape(props.username, id)
		emit('updated')
	} catch (error) {
		handleError(error as Error)
	}
}

async function selectModel(model: 'CLASSIC' | 'SLIM') {
	if (selectedModel.value === model) {
		return
	}

	try {
		wardrobe.value = await set_offline_wardrobe_variant(props.username, model)
		emit('updated')
	} catch (error) {
		handleError(error as Error)
	}
}

async function runSearch() {
	const query = searchQuery.value.trim()
	if (!query || isSearching.value) {
		return
	}

	isSearching.value = true
	hasSearched.value = true
	try {
		searchResults.value = await search_skins(query)
	} catch (error) {
		searchResults.value = []
		handleError(error as Error)
	} finally {
		isSearching.value = false
	}
}

async function useSearchResult(result: SkinSearchResult) {
	if (isBusy.value) {
		return
	}

	isAddingSkin.value = true
	try {
		const response = await fetch(result.texture)
		const bytes = new Uint8Array(await response.arrayBuffer())
		wardrobe.value = await add_offline_wardrobe_skin(props.username, bytes, result.variant)

		searchResults.value = searchResults.value.filter((entry) => entry.id !== result.id)
		if (searchResults.value.length === 0) {
			hasSearched.value = false
		}

		addNotification({ type: 'success', title: formatMessage(messages.skinUpdatedTitle) })
		emit('updated')
	} catch (error) {
		handleError(error as Error)
	} finally {
		isAddingSkin.value = false
	}
}

onMounted(loadWardrobe)
watch(
	() => props.username,
	() => {
		searchQuery.value = ''
		searchResults.value = []
		hasSearched.value = false
		void loadWardrobe()
	},
)
</script>

<style scoped>
.offline-skin-layout {
	display: grid;
	grid-template-columns: minmax(0, 1fr) minmax(0, 2.5fr);
	gap: 2.5rem;
}

@media (max-width: 700px) {
	.offline-skin-layout {
		grid-template-columns: 1fr;
	}
}
</style>
