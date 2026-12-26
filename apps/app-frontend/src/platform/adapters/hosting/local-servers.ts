export const hostingPlans = [
	{ id: 'small', name: 'Малий', ramMb: 4096 },
	{ id: 'medium', name: 'Середній', ramMb: 6144 },
	{ id: 'large', name: 'Великий', ramMb: 8192 },
] as const

export type HostingPlanId = (typeof hostingPlans)[number]['id']

export type LocalHostingStatus = 'READY' | 'ONLINE' | 'STOPPED'

export type LocalHostingServer = {
	server_id: string
	name?: string
	plan: HostingPlanId
	region: string
	version: string
	status: LocalHostingStatus
	created_at: string
}

export function hostingStorageKey(userId: string): string {
	return `kumo_hosting_servers_${userId}`
}

function isLocalHostingServer(value: unknown): value is LocalHostingServer {
	if (!value || typeof value !== 'object') return false
	const server = value as Partial<LocalHostingServer>
	return (
		typeof server.server_id === 'string' &&
		(server.name === undefined || typeof server.name === 'string') &&
		hostingPlans.some((plan) => plan.id === server.plan) &&
		typeof server.region === 'string' &&
		typeof server.version === 'string' &&
		(server.status === 'READY' || server.status === 'ONLINE' || server.status === 'STOPPED') &&
		typeof server.created_at === 'string'
	)
}

export function readLocalHostingServers(userId: string): LocalHostingServer[] {
	const stored = localStorage.getItem(hostingStorageKey(userId))
	if (!stored) return []
	const parsed: unknown = JSON.parse(stored)
	if (!Array.isArray(parsed) || !parsed.every(isLocalHostingServer)) {
		throw new Error('Не вдалося прочитати локальні сервери.')
	}
	return parsed
}

export function createLocalHostingServer(
	userId: string,
	plan: HostingPlanId,
	region: string,
	version: string,
): LocalHostingServer {
	const servers = readLocalHostingServers(userId)
	const server: LocalHostingServer = {
		server_id: crypto.randomUUID(),
		plan,
		region,
		version: version.trim(),
		status: 'READY',
		created_at: new Date().toISOString(),
	}
	localStorage.setItem(hostingStorageKey(userId), JSON.stringify([...servers, server]))
	return server
}

export function updateLocalHostingServer(
	userId: string,
	serverId: string,
	changes: { name?: string; status?: LocalHostingStatus },
): LocalHostingServer {
	const servers = readLocalHostingServers(userId)
	const index = servers.findIndex((server) => server.server_id === serverId)
	if (index === -1) throw new Error('Сервер не знайдено.')

	const name = changes.name?.trim()
	if (changes.name !== undefined && (!name || name.length > 64)) {
		throw new Error('Назва має містити від 1 до 64 символів.')
	}

	const updated = {
		...servers[index],
		...(name !== undefined ? { name } : {}),
		...(changes.status !== undefined ? { status: changes.status } : {}),
	}
	servers[index] = updated
	localStorage.setItem(hostingStorageKey(userId), JSON.stringify(servers))
	return updated
}

export function deleteLocalHostingServer(userId: string, serverId: string): void {
	const servers = readLocalHostingServers(userId)
	const remaining = servers.filter((server) => server.server_id !== serverId)
	if (remaining.length === servers.length) throw new Error('Сервер не знайдено.')
	localStorage.setItem(hostingStorageKey(userId), JSON.stringify(remaining))
}
