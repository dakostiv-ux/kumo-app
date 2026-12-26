<script setup lang="ts">
import { ServerStackIcon } from '@modrinth/assets'
import { useRootBreadcrumb } from '@/shared/breadcrumbs'

import LocalServersPage from '@/features/hosting/local-servers-page.vue'
useRootBreadcrumb({
	slot: 'root',
	id: 'servers',
	label: 'Hosting',
	to: '/hosting/manage/',
	visual: { type: 'icon', component: ServerStackIcon },
})
</script>

<template>
	<LocalServersPage />
</template>
