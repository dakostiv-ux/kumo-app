<script setup lang="ts">
import { computed, ref, watch } from 'vue'

import { friendHeadUrl } from '@/helpers/friends-local'

const props = withDefaults(defineProps<{ name: string; size?: 'sm' | 'md' | 'lg' }>(), {
	size: 'lg',
})

const src = ref<string | null>(null)
const loading = ref(true)

const sizeClass = computed(() => {
	if (props.size === 'sm') return 'size-10 rounded-xl'
	if (props.size === 'md') return 'size-14 rounded-xl'
	return 'size-24 rounded-2xl'
})

const safeName = computed(() => (props.name ?? '').trim())
const initial = computed(() => safeName.value.charAt(0).toUpperCase() || '?')

watch(
	safeName,
	async (name) => {
		src.value = null
		if (!name) {
			loading.value = false
			return
		}
		loading.value = true
		src.value = await friendHeadUrl(name)
		loading.value = false
	},
	{ immediate: true },
)
</script>

<template>
	<div
		class="relative flex shrink-0 items-center justify-center overflow-hidden bg-surface-3 ring-1 ring-surface-4"
		:class="sizeClass"
	>
		<img
			v-if="src"
			:src="src"
			:alt="safeName"
			class="size-full object-contain drop-shadow-[0_10px_18px_rgba(0,0,0,0.35)]"
			draggable="false"
		/>
		<div
			v-else
			class="flex size-full items-center justify-center bg-gradient-to-br from-brand to-brand/35 text-white"
			:class="loading ? 'animate-pulse' : ''"
		>
			<span
				class="font-bold"
				:class="size === 'sm' ? 'text-sm' : size === 'md' ? 'text-lg' : 'text-3xl'"
			>
				{{ initial }}
			</span>
		</div>
	</div>
</template>
