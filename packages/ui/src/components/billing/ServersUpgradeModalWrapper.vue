<script setup lang="ts">
import type { Archon, Labrinth } from '@modrinth/api-client'
import { injectModrinthClient, ModrinthServersPurchaseModal } from '@modrinth/ui'
import { computed, ref } from 'vue'

const props = defineProps<{
	products: Labrinth.Billing.Internal.Product[]
	regions: Archon.Servers.v1.Region[]
}>()

const { archon } = injectModrinthClient()
const purchaseModal = ref<InstanceType<typeof ModrinthServersPurchaseModal> | null>(null)
const serverId = ref<string>()
const products = computed(() =>
	props.products.filter(
		(product) => product.metadata.type === 'pyro' || product.metadata.type === 'medal',
	),
)

function fetchStock(memoryMb: number[]): Promise<Archon.Servers.v1.StockResponse> {
	return serverId.value
		? archon.servers_v1.getUpgradeStock(serverId.value, memoryMb)
		: archon.servers_v1.getStock(memoryMb)
}

function open(id?: string) {
	if (!id) return
	serverId.value = id
	purchaseModal.value?.show('monthly')
}

function handleError(error: Error) {
	console.error('Unable to update hosting plan', error)
}

defineExpose({ open })
</script>

<template>
	<ModrinthServersPurchaseModal
		ref="purchaseModal"
		:available-products="products"
		:regions="regions"
		:server-id="serverId"
		:fetch-stock="fetchStock"
		:on-error="handleError"
		plan-stage
	/>
</template>
