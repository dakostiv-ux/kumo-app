<template>
	<Card>
		<div v-if="translatedBody" class="mb-3 flex justify-end">
			<Button size="small" @click="showOriginal = !showOriginal">
				{{
					formatMessage(showOriginal ? messages.showTranslation : messages.showOriginal)
				}}
			</Button>
		</div>
		<p v-if="translating" class="m-0 mb-2 text-sm text-secondary">
			{{ formatMessage(messages.translating) }}
		</p>
		<ProjectPageDescription :description="displayBody" />
	</Card>
</template>

<script setup>
import { Button, Card, defineMessages, ProjectPageDescription, useVIntl } from '@modrinth/ui'
import { computed, ref, shallowRef, watch } from 'vue'

import {
	autoTranslateEnabled,
	translateHtmlContent,
	translationTargetLang,
} from '@/features/translation/service'

const { formatMessage } = useVIntl()

const messages = defineMessages({
	showOriginal: {
		id: 'app.project.description.show-original',
		defaultMessage: 'Показати оригінал',
	},
	showTranslation: {
		id: 'app.project.description.show-translation',
		defaultMessage: 'Показати переклад',
	},
	translating: {
		id: 'app.project.description.translating',
		defaultMessage: 'Перекладається…',
	},
})

const props = defineProps({
	project: {
		type: Object,
		default: () => {},
	},
})

const originalBody = computed(() => props.project?.body ?? '')
const translatedBody = shallowRef('')
const translating = ref(false)
const showOriginal = ref(false)

const displayBody = computed(() =>
	translatedBody.value && !showOriginal.value ? translatedBody.value : originalBody.value,
)

watch(
	[originalBody, autoTranslateEnabled, translationTargetLang],
	async ([body, enabled, targetLang]) => {
		showOriginal.value = false
		translatedBody.value = ''
		if (!body || !enabled || !targetLang) return

		translating.value = true
		try {
			translatedBody.value = await translateHtmlContent(body)
		} finally {
			translating.value = false
		}
	},
	{ immediate: true },
)
</script>

<script>
export default {
	name: 'Description',
}
</script>
