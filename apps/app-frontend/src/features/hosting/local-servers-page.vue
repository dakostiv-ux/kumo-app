<script setup lang="ts">
import {
	Button,
	injectAuth,
	injectModrinthClient,
	injectNotificationManager,
	NewModal,
	useVIntl,
} from '@modrinth/ui'
import { regionOverrides } from '@modrinth/ui/src/utils/regions.ts'
import { useQuery } from '@tanstack/vue-query'
import { computed, onMounted, onUnmounted, ref, watch } from 'vue'
import { useRouter } from 'vue-router'

import {
	createLocalHostingServer,
	hostingPlans,
	hostingStorageKey,
	type HostingPlanId,
	type LocalHostingServer,
	type LocalHostingStatus,
	deleteLocalHostingServer,
	updateLocalHostingServer,
	readLocalHostingServers,
} from '@/platform/adapters/hosting/local-servers'

const auth = injectAuth()
const client = injectModrinthClient()
const { addNotification } = injectNotificationManager()
const { formatMessage } = useVIntl()
const router = useRouter()
const modal = ref<InstanceType<typeof NewModal>>()
const detailsModal = ref<InstanceType<typeof NewModal>>()
const selectedServerId = ref<string>()
const nameDraft = ref('')
const confirmDelete = ref(false)
const userId = computed(() => auth.user.value?.id)
const servers = ref<LocalHostingServer[]>([])
const storageError = ref('')
const selectedServer = computed(() =>
	servers.value.find((server) => server.server_id === selectedServerId.value),
)
const step = ref<'plan' | 'region' | 'review'>('plan')
const plan = ref<HostingPlanId>('medium')
const region = ref('us-sjc')
const version = ref('')
const showRemote = ref(false)

const regions = Object.entries(regionOverrides).map(([id, region]) => ({
	id,
	name: region.name ? formatMessage(region.name) : id,
}))

const selectedPlan = computed(() => hostingPlans.find((item) => item.id === plan.value)!)
const selectedRegion = computed(
	() => regions.find((item) => item.id === region.value)?.name ?? region.value,
)
const stepTitle = computed(
	() =>
		({
			plan: 'План',
			region: 'Регіон',
			review: 'Огляд',
		})[step.value],
)

const {
	data: remoteServers,
	isFetching: remoteLoading,
	error: remoteError,
	refetch: refetchRemote,
} = useQuery({
	queryKey: computed(() => ['hosting', 'remote-servers', userId.value]),
	queryFn: () => client.archon.servers_v0.list({ limit: 100 }),
	enabled: computed(() => !!userId.value && showRemote.value),
	retry: false,
})

function reloadLocalServers() {
	storageError.value = ''
	try {
		servers.value = userId.value ? readLocalHostingServers(userId.value) : []
	} catch {
		servers.value = []
		storageError.value = 'Не вдалося прочитати локальні сервери.'
	}
}

watch(
	userId,
	() => {
		showRemote.value = false
		modal.value?.hide()
		detailsModal.value?.hide()
		selectedServerId.value = undefined
		reloadLocalServers()
	},
	{ immediate: true },
)

function onStorage(event: StorageEvent) {
	if (userId.value && (event.key === null || event.key === hostingStorageKey(userId.value))) {
		reloadLocalServers()
		if (selectedServerId.value && !selectedServer.value) {
			detailsModal.value?.hide()
			selectedServerId.value = undefined
		}
	}
}

onMounted(() => window.addEventListener('storage', onStorage))
onUnmounted(() => window.removeEventListener('storage', onStorage))

function openCreate() {
	if (!userId.value) {
		void auth.requestSignIn('/hosting/manage')
		return
	}
	if (storageError.value) {
		addNotification({ title: 'Помилка сховища', text: storageError.value, type: 'error' })
		return
	}
	step.value = 'plan'
	plan.value = 'medium'
	region.value = 'us-sjc'
	version.value = ''
	modal.value?.show()
}

function createServer() {
	if (!userId.value || !version.value.trim()) return
	try {
		createLocalHostingServer(userId.value, plan.value, region.value, version.value)
		servers.value = readLocalHostingServers(userId.value)
		modal.value?.hide()
		addNotification({
			title: 'Сервер збережено',
			text: 'Локальна конфігурація готова.',
			type: 'success',
		})
	} catch (error) {
		console.error('[Kumo Hosting] Local save failed', error)
		addNotification({
			title: 'Помилка збереження',
			text: 'Перевірте локальне сховище.',
			type: 'error',
		})
	}
}

function planName(id: HostingPlanId) {
	return hostingPlans.find((item) => item.id === id)?.name ?? id
}

function regionName(id: string) {
	return regions.find((item) => item.id === id)?.name ?? id
}

function serverName(server: LocalHostingServer) {
	return server.name || `${planName(server.plan)} · ${server.server_id.slice(0, 8)}`
}

function openDetails(server: LocalHostingServer) {
	selectedServerId.value = server.server_id
	nameDraft.value = serverName(server)
	confirmDelete.value = false
	detailsModal.value?.show()
}

function updateServer(changes: { name?: string; status?: LocalHostingStatus }) {
	if (!userId.value || !selectedServerId.value) return
	try {
		const updated = updateLocalHostingServer(userId.value, selectedServerId.value, changes)
		reloadLocalServers()
		if (changes.name !== undefined) {
			nameDraft.value = serverName(updated)
			addNotification({ title: 'Назву збережено', text: serverName(updated), type: 'success' })
		}
	} catch (error) {
		console.error('[Kumo Hosting] Local update failed', error)
		addNotification({
			title: 'Помилка збереження',
			text: 'Не вдалося оновити локальну конфігурацію.',
			type: 'error',
		})
	}
}

function deleteServer() {
	if (!userId.value || !selectedServerId.value) return
	try {
		deleteLocalHostingServer(userId.value, selectedServerId.value)
		reloadLocalServers()
		detailsModal.value?.hide()
		selectedServerId.value = undefined
		addNotification({
			title: 'Сервер видалено',
			text: 'Локальну конфігурацію видалено зі списку.',
			type: 'success',
		})
	} catch (error) {
		console.error('[Kumo Hosting] Local deletion failed', error)
		addNotification({
			title: 'Помилка видалення',
			text: 'Не вдалося видалити локальну конфігурацію.',
			type: 'error',
		})
	}
}
</script>

<template>
	<main class="mx-auto flex w-full max-w-5xl flex-col gap-5 p-6">
		<div class="flex flex-wrap items-center justify-between gap-3">
			<h1 class="m-0 text-2xl font-extrabold text-contrast">Kumo Hosting</h1>
			<Button type="colored" color="brand" @click="openCreate">
				{{ userId ? 'Створити сервер' : 'Увійти' }}
			</Button>
		</div>

		<template v-if="userId">
			<p class="m-0 text-secondary">
				Локальні конфігурації серверів зберігаються на цьому пристрої.
			</p>
			<p v-if="storageError" role="alert" class="text-red">{{ storageError }}</p>
			<p v-else-if="!servers.length" class="text-secondary">Локальних серверів ще немає.</p>
			<ul v-else class="m-0 flex list-none flex-col gap-3 p-0">
				<li v-for="server in servers" :key="server.server_id">
					<button
						type="button"
						class="w-full cursor-pointer rounded-2xl border-0 bg-surface-2 p-4 text-left hover:bg-surface-3 focus-visible:outline focus-visible:outline-2 focus-visible:outline-brand"
						@click="openDetails(server)"
					>
						<span class="flex flex-wrap items-center justify-between gap-2">
							<strong class="text-contrast">{{ serverName(server) }}</strong>
							<span class="rounded-lg bg-surface-3 px-2 py-1 text-sm text-secondary">{{
								server.status
							}}</span>
						</span>
						<span class="mt-1 block text-sm text-secondary"
							>{{ planName(server.plan) }} · {{ server.version }} ·
							{{ regionName(server.region) }}</span
						>
						<span class="mt-1 block break-all text-xs text-secondary">{{ server.server_id }}</span>
					</button>
				</li>
			</ul>

			<div class="flex flex-col items-start gap-3">
				<Button v-if="!showRemote" @click="showRemote = true">Показати віддалені сервери</Button>
				<template v-else>
					<h2 class="m-0 text-xl text-contrast">Віддалені сервери</h2>
					<p v-if="remoteLoading" class="text-secondary">Завантаження…</p>
					<div v-else-if="remoteError" class="flex items-center gap-3">
						<span class="text-secondary">Не вдалося завантажити віддалені сервери.</span>
						<Button @click="refetchRemote()">Повторити</Button>
					</div>
					<template v-else>
						<p v-if="!remoteServers?.servers.length" class="text-secondary">
							Віддалених серверів немає.
						</p>
						<Button
							v-for="server in remoteServers?.servers ?? []"
							:key="server.server_id"
							@click="router.push('/hosting/manage/' + encodeURIComponent(server.server_id))"
							>{{ server.name }}</Button
						>
					</template>
				</template>
			</div>
		</template>

		<NewModal ref="modal" :header="'Kumo Hosting · ' + stepTitle" max-width="560px">
			<div v-if="step === 'plan'" class="flex flex-col gap-3">
				<label
					v-for="item in hostingPlans"
					:key="item.id"
					class="flex items-center gap-3 rounded-xl bg-surface-2 p-3"
				>
					<input v-model="plan" type="radio" :value="item.id" />
					<span>{{ item.name }} · {{ item.ramMb / 1024 }} GB RAM · Безкоштовно</span>
				</label>
			</div>
			<div v-else-if="step === 'region'" class="flex flex-col gap-3">
				<label class="flex flex-col gap-1">
					Регіон
					<select
						v-model="region"
						class="rounded-xl border border-surface-5 bg-surface-2 p-2 text-contrast"
					>
						<option v-for="item in regions" :key="item.id" :value="item.id">{{ item.name }}</option>
					</select>
				</label>
				<label class="flex flex-col gap-1">
					Версія Minecraft
					<input
						v-model="version"
						maxlength="64"
						placeholder="Наприклад, 1.21.1"
						class="rounded-xl border border-surface-5 bg-surface-2 p-2 text-contrast"
					/>
				</label>
			</div>
			<div v-else class="flex flex-col gap-2 rounded-xl bg-surface-2 p-4">
				<strong class="text-contrast">{{ selectedPlan.name }} · Безкоштовно</strong>
				<span>{{ selectedRegion }} · {{ version.trim() }}</span>
				<span class="text-sm text-secondary"
					>Буде збережено локальну конфігурацію зі статусом READY.</span
				>
			</div>
			<div class="mt-4 flex justify-between gap-2">
				<Button v-if="step !== 'plan'" @click="step = step === 'review' ? 'region' : 'plan'"
					>Назад</Button
				>
				<Button v-else @click="modal?.hide()">Скасувати</Button>
				<Button v-if="step === 'plan'" type="colored" color="brand" @click="step = 'region'"
					>Далі</Button
				>
				<Button
					v-else-if="step === 'region'"
					type="colored"
					color="brand"
					:disabled="!version.trim()"
					@click="step = 'review'"
					>Огляд</Button
				>
				<Button v-else type="colored" color="brand" @click="createServer"
					>Створити сервер — Free</Button
				>
			</div>
		</NewModal>

		<NewModal ref="detailsModal" header="Kumo Hosting · Керування сервером" max-width="560px">
			<div v-if="selectedServer" class="flex flex-col gap-4">
				<div class="flex items-center justify-between gap-2">
					<strong class="text-lg text-contrast">{{ serverName(selectedServer) }}</strong>
					<span class="rounded-lg bg-surface-3 px-2 py-1 text-sm text-secondary">{{
						selectedServer.status
					}}</span>
				</div>
				<dl class="m-0 grid grid-cols-[auto_1fr] gap-x-4 gap-y-2 text-sm">
					<dt class="text-secondary">Тариф</dt>
					<dd class="m-0 text-contrast">{{ planName(selectedServer.plan) }}</dd>
					<dt class="text-secondary">Minecraft</dt>
					<dd class="m-0 text-contrast">{{ selectedServer.version }}</dd>
					<dt class="text-secondary">Регіон</dt>
					<dd class="m-0 text-contrast">{{ regionName(selectedServer.region) }}</dd>
					<dt class="text-secondary">ID сервера</dt>
					<dd class="m-0 break-all text-contrast">{{ selectedServer.server_id }}</dd>
					<dt class="text-secondary">Локальна адреса</dt>
					<dd class="m-0 text-contrast">127.0.0.1:25565</dd>
				</dl>
				<form class="flex flex-col gap-2" @submit.prevent="updateServer({ name: nameDraft })">
					<label class="flex flex-col gap-1">
						Назва сервера
						<input
							v-model="nameDraft"
							maxlength="64"
							class="rounded-xl border border-surface-5 bg-surface-2 p-2 text-contrast"
						/>
					</label>
					<Button
						native-type="submit"
						type="colored"
						color="brand"
						:disabled="!nameDraft.trim() || nameDraft.trim() === serverName(selectedServer)"
					>
						Зберегти назву
					</Button>
				</form>
				<p class="m-0 text-sm text-secondary">
					Перемикання змінює локальний стан конфігурації. Процес Minecraft не запускається.
				</p>
				<div class="flex flex-wrap gap-2">
					<Button
						v-if="selectedServer.status !== 'ONLINE'"
						type="colored"
						color="brand"
						@click="updateServer({ status: 'ONLINE' })"
					>
						Запустити
					</Button>
					<Button v-else @click="updateServer({ status: 'STOPPED' })">Зупинити</Button>
					<Button v-if="!confirmDelete" @click="confirmDelete = true">Видалити сервер</Button>
				</div>
				<div v-if="confirmDelete" class="flex flex-col gap-2 rounded-xl bg-surface-2 p-3">
					<span>Видалити локальну конфігурацію сервера?</span>
					<div class="flex flex-wrap gap-2">
						<Button @click="deleteServer">Підтвердити видалення</Button>
						<Button @click="confirmDelete = false">Скасувати</Button>
					</div>
				</div>
			</div>
		</NewModal>
	</main>
</template>
