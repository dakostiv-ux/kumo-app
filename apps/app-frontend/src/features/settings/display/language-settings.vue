<template>
	<div>
		<SharedLanguageSettings product="app" :persist-locale="persistLocale" />

		<div class="mt-6 flex items-center justify-between gap-4">
			<div>
				<h2 class="m-0 text-lg font-semibold text-contrast">
					{{ formatMessage(messages.autoTranslateTitle) }}
				</h2>
				<p class="m-0 mt-1 text-secondary">
					{{ formatMessage(messages.autoTranslateDescription) }}
				</p>
			</div>
			<Toggle
				id="auto-translate-content"
				:aria-label="formatMessage(messages.autoTranslateTitle)"
				:model-value="autoTranslateEnabled"
				@update:model-value="setAutoTranslateEnabled"
			/>
		</div>
	</div>
</template>

<script setup lang="ts">
import { LanguageSettings as SharedLanguageSettings, Toggle, defineMessages, useVIntl } from '@modrinth/ui'

import { get, set } from '@/helpers/settings.ts'
import {
	autoTranslateEnabled,
	setAutoTranslateEnabled,
} from '@/features/translation/service'

const { formatMessage } = useVIntl()

const messages = defineMessages({
	autoTranslateTitle: {
		id: 'app.settings.language.auto-translate.title',
		defaultMessage: 'Автопереклад описів модів та збірок (Google Translate)',
	},
	autoTranslateDescription: {
		id: 'app.settings.language.auto-translate.description',
		defaultMessage:
			'Перекладає описи, списки змін і категорії контенту Modrinth на обрану мову інтерфейсу. Переклади зберігаються в окремому кеші, який не видаляється очищенням кешу застосунку.',
	},
})

async function persistLocale(locale: string): Promise<void> {
	const settings = await get()
	if (settings.locale === locale) return
	await set({ ...settings, locale })
}
</script>
