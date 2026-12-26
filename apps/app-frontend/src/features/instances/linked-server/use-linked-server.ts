import type { Archon } from '@modrinth/api-client'
import { useStorage } from '@vueuse/core'
import { computed, type Ref } from 'vue'

import type { GameInstance } from '@/helpers/types'

type LinkedServerMetadata = {
	sharedInstanceId: string
	address: string
	region?: string
}

export function linkedServerMetadata(
	server: Archon.Servers.v1.ServerFull,
	sharedInstanceId: string,
	address: string,
): LinkedServerMetadata {
	const location = server.location
	return {
		sharedInstanceId,
		address,
		region:
			location.status === 'assigned' && location.location_metadata.region_should_be_user_displayed
				? location.location_metadata.region
				: undefined,
	}
}

/** Last known hosting metadata per instance, used while offline or before the linked server loads. */
export function useLinkedServerCache() {
	return useStorage<Record<string, LinkedServerMetadata>>('hosting-instance-metadata', {})
}

export function useLinkedServer(instance: Ref<GameInstance | undefined>, _offline: Ref<boolean>) {
	const cache = useLinkedServerCache()
	const saved = computed(() => {
		const current = instance.value
		const metadata = current && cache.value[current.id]
		return metadata?.sharedInstanceId === current?.shared_instance?.id ? metadata : undefined
	})
	const isHostingInstance = computed(
		() => !!saved.value || !!instance.value?.shared_instance?.server_manager_name,
	)
	const address = computed(() => saved.value?.address)
	return {
		isHostingInstance,
		onlineStatus: computed<ArchonOnlineStatus>(() => null),
		region: computed(() => saved.value?.region),
		address,
	}
}

type ArchonOnlineStatus = 'unknown' | 'running' | 'stopped' | null
