<script setup lang="ts">
import type { Archon, Labrinth } from '@modrinth/api-client'
import { ExternalIcon } from '@modrinth/assets'
import { computed } from 'vue'

import { useVIntl } from '../../composables/i18n'
import { regionOverrides } from '../../utils/regions'
import Checkbox from '../base/Checkbox.vue'
import TagItem from '../base/TagItem.vue'
import ModrinthServersIcon from '../servers/ModrinthServersIcon.vue'
import ServersRegionPing from './ServersRegionPing.vue'
import ServersSpecs from './ServersSpecs.vue'

const { formatMessage } = useVIntl()

const props = defineProps<{
	plan: Labrinth.Billing.Internal.Product
	region: Archon.Servers.v1.Region
	ping?: number
}>()
const acceptedEula = defineModel<boolean>('acceptedEula', { required: true })
const specs = computed(() => {
	const metadata = props.plan.metadata
	return metadata.type === 'pyro' || metadata.type === 'medal' ? metadata : undefined
})
const regionName = computed(() => {
	const name = regionOverrides[props.region.shortcode]?.name
	return name ? formatMessage(name) : props.region.display_name
})
</script>

<template>
	<div class="grid gap-4 sm:grid-cols-[3fr_2fr]">
		<div class="rounded-2xl bg-surface-2 p-4">
			<div class="mb-3 flex items-center gap-2">
				<ModrinthServersIcon class="h-5 w-fit" />
				<TagItem>Kumo Hosting</TagItem>
			</div>
			<ServersSpecs
				v-if="specs"
				class="!grid sm:grid-cols-2"
				:ram="specs.ram"
				:storage="specs.storage"
				:cpus="specs.cpu"
			/>
		</div>
		<div class="flex flex-col items-center justify-center gap-2 rounded-2xl bg-surface-2 p-4">
			<span class="font-semibold">{{ regionName }}</span>
			<ServersRegionPing :ping="ping" />
		</div>
	</div>
	<div class="mt-4 rounded-2xl bg-surface-2 p-4">
		<div class="font-bold text-contrast">Free · 0 грн</div>
		<p class="mb-0 mt-1 text-sm text-secondary">
			All Kumo Hosting plans are free. No card or subscription is required.
		</p>
	</div>
	<div class="mt-4 flex items-center gap-1 text-sm">
		<Checkbox
			v-model="acceptedEula"
			label="I acknowledge that I have read and agree to the"
			description="I acknowledge that I have read and agree to the Minecraft EULA"
		/>
		<a
			class="text-brand underline"
			href="https://www.minecraft.net/en-us/eula"
			target="_blank"
			rel="noopener noreferrer"
		>
			Minecraft EULA <ExternalIcon class="mb-0.5 ml-0.5 size-3" />
		</a>
	</div>
</template>
