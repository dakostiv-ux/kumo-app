<script setup lang="ts">
import { defineMessages, Toggle, useVIntl } from '@modrinth/ui'

import { type SidebarModule, setSidebarModule, sidebarModules } from '@/app/runtime/sidebar-modules'

const { formatMessage } = useVIntl()
const messages = defineMessages({
	title: {
		id: 'app.settings.sidebar-modules.title',
		defaultMessage: 'Sidebar modules and buttons',
	},
	description: {
		id: 'app.settings.sidebar-modules.description',
		defaultMessage: 'Disabled modules stop their background activity and cannot be opened.',
	},
	skins: {
		id: 'app.settings.sidebar-modules.skins',
		defaultMessage: 'Skins (Wardrobe)',
	},
	screenshots: {
		id: 'app.settings.sidebar-modules.screenshots',
		defaultMessage: 'Gallery / Screenshots',
	},
	friends: {
		id: 'app.settings.sidebar-modules.friends',
		defaultMessage: 'Friends and auto radar',
	},
})

const modules: { id: SidebarModule; label: (typeof messages)[SidebarModule] }[] = [
	{ id: 'skins', label: messages.skins },
	{ id: 'screenshots', label: messages.screenshots },
	{ id: 'friends', label: messages.friends },
]
</script>

<template>
	<section class="mt-8 border-0 border-t border-solid border-divider pt-6">
		<h2 class="m-0 text-xl font-semibold text-contrast">{{ formatMessage(messages.title) }}</h2>
		<p class="m-0 mt-1 text-secondary">{{ formatMessage(messages.description) }}</p>
		<div class="mt-4 flex flex-col gap-5">
			<div v-for="module in modules" :key="module.id" class="flex items-center justify-between gap-4">
				<span class="text-lg font-semibold text-contrast">{{ formatMessage(module.label) }}</span>
				<Toggle
					:id="'sidebar-module-' + module.id"
					:model-value="sidebarModules[module.id]"
					:aria-label="formatMessage(module.label)"
					@update:model-value="setSidebarModule(module.id, $event)"
				/>
			</div>
		</div>
	</section>
</template>
