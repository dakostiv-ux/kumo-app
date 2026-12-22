const DEFERRED_TASK_DELAY_MS = 800
const IDLE_TIMEOUT_MS = 2000

/**
 * Schedules non-critical startup work after the first rendered frame has had
 * time to paint. Uses an 800ms timeout followed by an idle callback, falling
 * back to a macrotask on webviews without requestIdleCallback.
 */
export function scheduleAfterFirstRender(task: () => void): () => void {
	let cancelled = false
	let idleHandle: number | null = null
	let fallbackHandle: ReturnType<typeof setTimeout> | null = null

	function runTask() {
		if (cancelled) return
		cancelled = true
		task()
	}

	function queueIdleTask() {
		if (cancelled) return
		if (typeof window.requestIdleCallback === 'function') {
			idleHandle = window.requestIdleCallback(() => runTask(), { timeout: IDLE_TIMEOUT_MS })
			return
		}
		fallbackHandle = setTimeout(runTask, 0)
	}

	const delayHandle = setTimeout(queueIdleTask, DEFERRED_TASK_DELAY_MS)

	return () => {
		cancelled = true
		clearTimeout(delayHandle)
		if (idleHandle !== null && typeof window.cancelIdleCallback === 'function') {
			window.cancelIdleCallback(idleHandle)
		}
		if (fallbackHandle !== null) clearTimeout(fallbackHandle)
	}
}
