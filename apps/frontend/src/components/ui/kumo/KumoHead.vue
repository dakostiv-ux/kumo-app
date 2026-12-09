<template>
	<img
		:src="source"
		:alt="alt"
		class="rounded-full bg-surface-4 object-cover"
		:style="{ width: size, height: size }"
		@error="step"
	/>
</template>

<script setup lang="ts">
import { computed, ref, watch } from 'vue'

const props = withDefaults(defineProps<{ name: string; size?: string; alt?: string }>(), {
	name: '',
	size: '2rem',
	alt: '',
})

const FALLBACK =
	"data:image/svg+xml;utf8,<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 64 64'><rect width='64' height='64' fill='%238b8b8b'/><rect x='12' y='22' width='10' height='10' fill='%23f2f2f2'/><rect x='42' y='22' width='10' height='10' fill='%23f2f2f2'/><rect x='26' y='42' width='12' height='4' fill='%233b2a1d'/></svg>"

const stage = ref(0)

watch(
	() => props.name,
	() => {
		stage.value = 0
	},
)

const source = computed(() => {
	const name = encodeURIComponent(props.name.trim())
	if (!name || stage.value > 1) {
		return FALLBACK
	}
	return stage.value === 0
		? `https://mc-heads.net/avatar/${name}/64`
		: `https://minotar.net/helm/${name}/64`
})

function step() {
	stage.value += 1
}
</script>
