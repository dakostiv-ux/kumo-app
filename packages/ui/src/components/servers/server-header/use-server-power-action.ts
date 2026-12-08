import { computed, type Ref, ref } from 'vue'

import { defineMessages, useVIntl } from '#ui/composables/i18n'
import { useServerPermissions } from '#ui/composables/server-permissions'
import {
	injectModrinthClient,
	injectModrinthServerContext,
	injectNotificationManager,
} from '#ui/providers'

export type PowerAction = 'Start' | 'Stop' | 'Restart' | 'Kill'

export function useServerPowerAction(options?: { disabled?: Ref<boolean> }) {
	const { formatMessage } = useVIntl()

	const messages = defineMessages({
		start: { id: 'servers.power.start', defaultMessage: 'Start' },
		stop: { id: 'servers.power.stop', defaultMessage: 'Stop' },
		restart: { id: 'servers.power.restart', defaultMessage: 'Restart' },
		kill: { id: 'servers.power.kill-server', defaultMessage: 'Kill server' },
		starting: { id: 'servers.power.starting', defaultMessage: 'Starting' },
		stopping: { id: 'servers.power.stopping', defaultMessage: 'Stopping' },
		startingTooltip: {
			id: 'servers.power.starting-tooltip',
			defaultMessage: 'Your server is starting',
		},
		failedTitle: {
			id: 'servers.power.failed-action-title',
			defaultMessage: 'Failed to {action} server',
		},
		failedText: {
			id: 'servers.power.failed-action-text',
			defaultMessage: 'An error occurred while performing this action.',
		},
	})

	const client = injectModrinthClient()
	const { serverId, powerState, busyReasons } = injectModrinthServerContext()
	const { addNotification } = injectNotificationManager()
	const { canUsePowerActions, permissionDeniedMessage } = useServerPermissions()
	const pendingAction = ref<PowerAction | null>(null)
	const isStartingRequest = computed(() => pendingAction.value === 'Start')

	const isInstalling = computed(() =>
		busyReasons.value.some((reason) => reason.reason.id === 'servers.busy.installing'),
	)
	const isRunning = computed(() => powerState.value === 'running')
	const isStopping = computed(() => powerState.value === 'stopping')
	const isStarting = computed(() => powerState.value === 'starting')
	const isTransitioning = computed(() => isStarting.value || isStopping.value)

	const showStopSplit = computed(() => isRunning.value || isStarting.value || isStopping.value)
	const showRestartButton = computed(() => isRunning.value || isStarting.value)

	const isBlockedByPropsBusyOrPermission = computed(
		() =>
			!canUsePowerActions.value ||
			pendingAction.value !== null ||
			Boolean(options?.disabled?.value) ||
			busyReasons.value.length > 0,
	)

	const busyTooltip = computed(() => {
		if (!canUsePowerActions.value) return permissionDeniedMessage.value
		if (isStarting.value) return formatMessage(messages.startingTooltip)
		return busyReasons.value.length > 0 ? formatMessage(busyReasons.value[0].reason) : undefined
	})

	const canTakeAction = computed(
		() => !isTransitioning.value && !isBlockedByPropsBusyOrPermission.value,
	)

	const canKill = computed(
		() =>
			!isBlockedByPropsBusyOrPermission.value &&
			(isStopping.value || isRunning.value || isStarting.value),
	)

	const primaryActionText = computed(() => {
		switch (powerState.value) {
			case 'running':
			case 'starting':
				return formatMessage(messages.restart)
			case 'stopping':
				return formatMessage(messages.stopping)
			default:
				return formatMessage(messages.start)
		}
	})

	async function sendPowerAction(action: PowerAction) {
		if (pendingAction.value) return
		pendingAction.value = action
		try {
			await client.archon.servers_v0.power(serverId, action)
		} catch (error) {
			console.error(`Error performing ${action} on server:`, error)
			const actionMessages: Record<PowerAction, string> = {
				Start: formatMessage(messages.start),
				Stop: formatMessage(messages.stop),
				Restart: formatMessage(messages.restart),
				Kill: formatMessage(messages.kill),
			}
			addNotification({
				type: 'error',
				title: formatMessage(messages.failedTitle, { action: actionMessages[action] }),
				text: formatMessage(messages.failedText),
			})
		} finally {
			pendingAction.value = null
		}
	}

	function initiateAction(action: PowerAction) {
		if (action === 'Kill') {
			if (!canKill.value) return
		} else {
			if (!canTakeAction.value) return
		}
		void sendPowerAction(action)
	}

	function handlePrimaryAction() {
		initiateAction(isRunning.value ? 'Restart' : 'Start')
	}

	return {
		isStartingRequest,
		isInstalling,
		isRunning,
		isStopping,
		isTransitioning,
		showStopSplit,
		showRestartButton,
		busyTooltip,
		canTakeAction,
		canKill,
		primaryActionText,
		sendPowerAction,
		initiateAction,
		handlePrimaryAction,
	}
}
