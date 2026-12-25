<script setup lang="ts">
import { type Archon, type Labrinth, ModrinthApiError } from '@modrinth/api-client'
import {
	CheckCircleIcon,
	ChevronRightIcon,
	LeftArrowIcon,
	RightArrowIcon,
	SpinnerIcon,
	XIcon,
} from '@modrinth/assets'
import { useQueryClient } from '@tanstack/vue-query'
import { computed, onBeforeUnmount, ref, useTemplateRef } from 'vue'

import { Button } from '#ui/components/base/buttons'
import { injectModrinthClient } from '#ui/providers/api-client'
import { injectNotificationManager } from '#ui/providers/web-notifications.ts'

import { useVIntl } from '../../composables/i18n'
import { useRegionPings } from '../../composables/region-pings'
import { commonMessages } from '../../utils'
import NewModal from '../modal/NewModal.vue'
import PlanSelector from './ServersPurchase0Plan.vue'
import RegionSelector from './ServersPurchase1Region.vue'
import ConfirmPurchase from './ServersPurchase3Review.vue'

export type ServerBillingInterval = 'monthly' | 'quarterly' | 'yearly'
type Step = 'plan' | 'region' | 'review'

const props = defineProps<{
	regions: Archon.Servers.v1.Region[]
	availableProducts: Labrinth.Billing.Internal.Product[]
	planStage?: boolean
	existingPlan?: Labrinth.Billing.Internal.Product
	serverId?: string
	fetchStock: (memoryMb: number[]) => Promise<Archon.Servers.v1.StockResponse>
	onError: (err: Error) => void
}>()

const emit = defineEmits<{
	(e: 'hide'): void
	(e: 'purchase-success'): void
}>()

const { formatMessage } = useVIntl()
const { labrinth } = injectModrinthClient()
const { addNotification } = injectNotificationManager()
const queryClient = useQueryClient()
const modal = useTemplateRef<InstanceType<typeof NewModal>>('modal')
const selectedPlan = ref<Labrinth.Billing.Internal.Product>()
const selectedInterval = ref<ServerBillingInterval>('quarterly')
const selectedRegion = ref<string>()
const projectId = ref<string>()
const currentStep = ref<Step>('plan')
const customServer = ref(false)
const acceptedEula = ref(false)
const submitting = ref(false)
const stock = ref<Archon.Servers.v1.StockResponse>()
const { regionPings, startRegionPings, startPingRefresh } = useRegionPings()
let stopPingRefresh: (() => void) | undefined
let stockRequestId = 0

const steps = computed<Step[]>(() =>
	props.planStage ? ['plan', 'region', 'review'] : ['region', 'review'],
)
const titles: Record<Step, string> = { plan: 'Plan', region: 'Region', review: 'Review' }
const currentIndex = computed(() => steps.value.indexOf(currentStep.value))
const currentRegion = computed(() =>
	props.regions.find((region) => region.shortcode === selectedRegion.value),
)
const canProceed = computed(() => {
	if (submitting.value) return false
	if (currentStep.value === 'region') return !!currentRegion.value && !!selectedPlan.value
	if (currentStep.value === 'review')
		return !!currentRegion.value && !!selectedPlan.value && acceptedEula.value
	return !!selectedPlan.value || customServer.value
})

async function loadStock() {
	const request = ++stockRequestId
	stock.value = undefined
	const memory = [
		...new Set(
			props.availableProducts.flatMap((product) =>
				product.metadata.type === 'pyro' || product.metadata.type === 'medal'
					? [product.metadata.ram]
					: [],
			),
		),
	]
	try {
		const result = await props.fetchStock(memory)
		if (request !== stockRequestId) return
		stock.value = result
		startRegionPings(result.regions)
	} catch (error) {
		if (request !== stockRequestId) return
		stock.value = { regions: [], total: {} }
		props.onError(error as Error)
	}
}

function show(
	interval: ServerBillingInterval,
	plan?: Labrinth.Billing.Internal.Product | null,
	project?: string,
) {
	selectedPlan.value =
		plan === null
			? undefined
			: (plan ??
				props.availableProducts.find(
					(product) => product.metadata.type === 'pyro' && product.metadata.ram === 6144,
				) ??
				props.availableProducts[0])
	customServer.value = !selectedPlan.value
	selectedInterval.value = interval
	selectedRegion.value = undefined
	acceptedEula.value = false
	projectId.value = project
	currentStep.value = props.planStage && plan === undefined ? 'plan' : 'region'
	void loadStock()
	stopPingRefresh?.()
	stopPingRefresh = startPingRefresh()
	modal.value?.show()
}

function chooseCustom() {
	customServer.value = true
	selectedPlan.value = undefined
}

function proceed() {
	if (!canProceed.value) return
	if (currentStep.value === 'plan') currentStep.value = 'region'
	else if (currentStep.value === 'region') currentStep.value = 'review'
	else void submit()
}

async function submit() {
	if (!selectedPlan.value || !selectedRegion.value || submitting.value) return
	submitting.value = true
	try {
		await labrinth.billing_internal.configureHostingServer({
			product_id: selectedPlan.value.id,
			region: selectedRegion.value,
			server_id: props.serverId,
			project_id: projectId.value,
		})
		modal.value?.hide()
		addNotification({
			title: props.serverId ? 'Plan updated' : 'Server created',
			text: 'Kumo Hosting is free. No payment method is required.',
			type: 'success',
		})
		await queryClient.invalidateQueries({ queryKey: ['servers'] })
		emit('purchase-success')
	} catch (error) {
		if (error instanceof ModrinthApiError && error.statusCode === 404) {
			let endpoint = '/_internal/billing/hosting/server'
			if (error.url) {
				try {
					const url = new URL(error.url)
					endpoint = url.origin + url.pathname
				} catch {
					// Keep the route path when the URL is relative.
				}
			}
			console.error('[Kumo Hosting] Route unavailable', { endpoint, status: 404 })
			props.onError(
				new Error('Hosting API is unavailable. Check the configured backend URL and deployment.'),
			)
		} else {
			props.onError(error as Error)
		}
	} finally {
		submitting.value = false
	}
}

function cleanup() {
	stockRequestId++
	stopPingRefresh?.()
	stopPingRefresh = undefined
}

function handleHide() {
	cleanup()
	emit('hide')
}

onBeforeUnmount(cleanup)
defineExpose({ show })
</script>

<template>
	<NewModal ref="modal" @hide="handleHide">
		<template #title>
			<div class="flex items-center gap-1 font-bold text-secondary">
				<template v-for="(step, index) in steps" :key="step">
					<button
						v-if="index < currentIndex"
						class="bg-transparent p-0 font-bold text-secondary"
						@click="currentStep = step"
					>
						{{ titles[step] }}
					</button>
					<span v-else :class="{ 'text-contrast': index === currentIndex }">{{
						titles[step]
					}}</span>
					<ChevronRightIcon
						v-if="index < steps.length - 1"
						class="h-5 w-5 text-secondary"
						stroke-width="3"
					/>
				</template>
			</div>
		</template>
		<div :class="currentStep === 'plan' ? 'w-[56rem] max-w-full' : 'w-[40rem] max-w-full'">
			<PlanSelector
				v-if="currentStep === 'plan'"
				v-model:plan="selectedPlan"
				v-model:interval="selectedInterval"
				:existing-plan="existingPlan"
				:available-products="availableProducts"
				:currency="'USD'"
				@choose-custom="chooseCustom"
				@proceed="proceed"
			/>
			<RegionSelector
				v-else-if="currentStep === 'region'"
				v-model:region="selectedRegion"
				v-model:plan="selectedPlan"
				:regions="regions"
				:stock="stock"
				:custom="customServer"
				:available-products="availableProducts"
				currency="USD"
				:interval="selectedInterval"
			/>
			<ConfirmPurchase
				v-else-if="currentRegion && selectedPlan"
				v-model:accepted-eula="acceptedEula"
				:plan="selectedPlan"
				:region="currentRegion"
				:ping="regionPings[currentRegion.shortcode]"
			/>
		</div>
		<div class="mt-4 flex justify-between gap-2">
			<Button
				v-if="currentIndex > 0"
				:disabled="submitting"
				@click="currentStep = steps[currentIndex - 1]"
			>
				<LeftArrowIcon /> {{ formatMessage(commonMessages.backButton) }}
			</Button>
			<Button v-else-if="currentStep !== 'plan'" @click="modal?.hide()">
				<XIcon /> {{ formatMessage(commonMessages.cancelButton) }}
			</Button>
			<Button
				v-if="currentStep !== 'plan'"
				type="colored"
				color="brand"
				:disabled="!canProceed"
				@click="proceed"
			>
				<template v-if="currentStep === 'review'">
					<SpinnerIcon v-if="submitting" class="animate-spin" /><CheckCircleIcon v-else />
					{{ serverId ? 'Confirm free plan change' : 'Create server — Free' }}
				</template>
				<template v-else
					>{{ formatMessage(commonMessages.nextButton) }} <RightArrowIcon
				/></template>
			</Button>
		</div>
	</NewModal>
</template>
