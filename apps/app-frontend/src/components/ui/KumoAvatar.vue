<script setup lang="ts">
import { computed, ref, watch } from 'vue'

import { STEVE_HEAD } from '@/app/runtime/kumo-credentials'

const props = withDefaults(defineProps<{ src?: string | null; alt?: string; size?: string; circle?: boolean }>(), {
	src: null,
	alt: '',
	size: '2rem',
	circle: false,
})

const failed = ref(false)
watch(() => props.src, () => { failed.value = false })
const source = computed(() => (!failed.value && props.src?.trim()) || STEVE_HEAD)
</script>

<template>
	<img
		:src="source"
		referrerpolicy="no-referrer"
		:alt="alt"
		:style="{ width: size, height: size }"
		class="shrink-0 bg-surface-4 object-cover"
		:class="[circle ? 'rounded-full' : 'rounded-xl', { 'pixelated': source === STEVE_HEAD }]"
		@error="failed = true"
	/>
</template>

<style scoped>
.pixelated {
	image-rendering: pixelated;
}
</style>
