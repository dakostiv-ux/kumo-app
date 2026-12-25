<script setup lang="ts">
import { computed } from 'vue'

import KumoAvatar from '@/components/ui/KumoAvatar.vue'

const props = withDefaults(
	defineProps<{ name: string; size?: 'sm' | 'md' | 'lg'; avatarUrl?: string | null }>(),
	{ size: 'lg', avatarUrl: null },
)

const size = computed(() => ({ sm: '2.5rem', md: '3.5rem', lg: '6rem' })[props.size])
</script>

<template>
	<KumoAvatar :src="avatarUrl" :alt="name" :size="size" />
</template>
