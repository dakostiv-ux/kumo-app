<template>
	<img
		:src="source"
		:alt="alt"
		class="rounded-full bg-surface-4 object-cover"
		:style="{ width: size, height: size, imageRendering: source === STEVE_HEAD ? 'pixelated' : undefined }"
		@error="failed = true"
	/>
</template>

<script setup lang="ts">
import { computed, ref, watch } from 'vue'

const props = withDefaults(
	defineProps<{ name?: string; size?: string; alt?: string; src?: string | null }>(),
	{ name: '', size: '2rem', alt: '', src: null },
)

const STEVE_HEAD = 'data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAgAAAAICAYAAADED76LAAAAwElEQVR4nGM0VhH8z8DAwMDDxgKi4ODLrz8MP379YWD6+OU7XABZEqSBg42FgYWdjZUhw96CQUJMlIGFi5fhz7fPDN9//mb4+PEDw8xDJxkYZyd7/ufnF2DgZGcF6wZJwgBIERNIMrR3GcP8I9pwnStOG4DFQHJwE0DgwLnrYNrBSBNhwtdv3xievnnKMH/zdgZeJlYwnrF6I1js2YcPDCws7P8Z3n7+zfDzxy+GS49vg2l2DjaGT19/M/BxszIAAPg3V9LYwx5AAAAAAElFTkSuQmCC'
const failed = ref(false)
watch(() => props.src, () => { failed.value = false })
const source = computed(() => (!failed.value && props.src?.trim()) || STEVE_HEAD)
</script>
