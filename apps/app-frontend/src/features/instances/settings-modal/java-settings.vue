<script setup lang="ts">
import {
	Chips,
	defineMessages,
	injectNotificationManager,
	Input,
	useVIntl,
} from '@modrinth/ui'
import { useQuery } from '@tanstack/vue-query'
import { computed } from 'vue'

import JavaSelector from '@/features/java/java-selector/index.vue'
import MemorySlider from '@/features/java/memory-slider.vue'
import { javaVersionsQueryOptions } from '@/features/java/queries'
import { edit } from '@/helpers/instance'
import { appSettingsQueryOptions, parseEnvVars, serializeEnvVars } from '@/helpers/settings.ts'
import type { RustClientSettings, RustGraphicsApi } from '@/helpers/types'
import { instanceRecommendedJavaQueryOptions } from '@/pages/instance/query-options'

import { injectInstanceSettings } from './instance-settings-context'
import SettingsSourceHeader from './settings-source-header.vue'
import { useSettingsSource } from './use-settings-source'

const { handleError } = injectNotificationManager()
const { formatMessage } = useVIntl()

const { instance } = injectInstanceSettings()

const isRust = computed(() => !!instance.value?.rust_client)
const rustGraphicsApi = computed<RustGraphicsApi>(
	() => instance.value?.rust_client?.graphics_api ?? 'auto',
)
const rustRenderDistance = computed(
	() => instance.value?.rust_client?.render_distance ?? 12,
)
const rustServerAddress = computed(
	() => instance.value?.rust_client?.server_address ?? '',
)

async function updateRustClient(patch: Partial<RustClientSettings>) {
	const current = instance.value
	if (!current?.rust_client) return
	await edit(current.id, {
		rust_client: { ...current.rust_client, ...patch },
	})
}

const settingsQuery = useQuery(appSettingsQueryOptions())
const javaVersionsQuery = useQuery(javaVersionsQueryOptions())
const recommendedJavaQuery = useQuery(
	computed(() => instanceRecommendedJavaQueryOptions(instance.value)),
)

await Promise.all([
	settingsQuery.suspense(),
	javaVersionsQuery.suspense(),
	recommendedJavaQuery.suspense(),
]).catch(handleError)

const recommendedJavaVersion = computed(() => recommendedJavaQuery.data.value)
const defaultJavaPath = computed(() =>
	recommendedJavaVersion.value
		? (javaVersionsQuery.data.value?.[recommendedJavaVersion.value]?.path ?? '')
		: '',
)
const defaultJavaArgs = computed(() => settingsQuery.data.value?.extra_launch_args.join(' ') ?? '')
const defaultEnvVars = computed(() => serializeEnvVars(settingsQuery.data.value?.custom_env_vars))
const defaultMemory = computed(() => settingsQuery.data.value?.memory.maximum ?? 0)

const {
	source,
	values: javaSettings,
	update,
	debouncedField,
} = useSettingsSource({
	read: (current) => ({
		javaPath: current.java_path ?? null,
		javaArgs: current.extra_launch_args?.join(' ') ?? null,
		envVars: current.custom_env_vars ? serializeEnvVars(current.custom_env_vars) : null,
		memory: current.memory?.maximum ?? null,
	}),
	write: (value) => ({
		java_path: value.javaPath ? value.javaPath.replace('java.exe', 'javaw.exe') : null,
		extra_launch_args:
			value.javaArgs !== null ? value.javaArgs.trim().split(/\s+/).filter(Boolean) : null,
		custom_env_vars: value.envVars !== null ? parseEnvVars(value.envVars) : null,
		memory: value.memory !== null ? { maximum: value.memory } : null,
	}),
	defaults: () => ({
		javaPath: defaultJavaPath.value,
		javaArgs: defaultJavaArgs.value,
		envVars: defaultEnvVars.value,
		memory: defaultMemory.value,
	}),
})

const javaArgs = debouncedField(
	() => javaSettings.value.javaArgs ?? defaultJavaArgs.value,
	(value) => update({ javaArgs: value }),
)
const envVars = debouncedField(
	() => javaSettings.value.envVars ?? defaultEnvVars.value,
	(value) => update({ envVars: value }),
)

const messages = defineMessages({
	settingsHeading: {
		id: 'instance.settings.tabs.java.settings-heading',
		defaultMessage: 'Java and memory settings',
	},
	javaInstallation: {
		id: 'instance.settings.tabs.java.java-installation',
		defaultMessage: 'Java installation',
	},
	recommendedJavaVersion: {
		id: 'instance.settings.tabs.java.recommended-java-version',
		defaultMessage: 'Java {version} is recommended for the Minecraft version of this instance.',
	},
	javaPathPlaceholder: {
		id: 'instance.settings.tabs.java.java-path-placeholder',
		defaultMessage: '/path/to/java',
	},
	javaMemory: {
		id: 'instance.settings.tabs.java.java-memory',
		defaultMessage: 'Memory allocation',
	},
	javaArguments: {
		id: 'instance.settings.tabs.java.java-arguments',
		defaultMessage: 'Java arguments',
	},
	enterJavaArguments: {
		id: 'instance.settings.tabs.java.enter-java-arguments',
		defaultMessage: 'Enter Java arguments...',
	},
	javaEnvironmentVariables: {
		id: 'instance.settings.tabs.java.environment-variables',
		defaultMessage: 'Environment variables',
	},
	enterEnvironmentVariables: {
		id: 'instance.settings.tabs.java.enter-environment-variables',
		defaultMessage: 'Enter environmental variables...',
	},
	hooks: {
		id: 'instance.settings.tabs.java.hooks',
		defaultMessage: 'Hooks',
	},
	rustHeading: {
		id: 'instance.settings.tabs.java.rust-heading',
		defaultMessage: 'Rust client settings',
	},
	graphicsApi: {
		id: 'instance.settings.tabs.java.graphics-api',
		defaultMessage: 'Graphics API',
	},
	renderDistance: {
		id: 'instance.settings.tabs.java.render-distance',
		defaultMessage: 'Render distance',
	},
	directServerIp: {
		id: 'instance.settings.tabs.java.direct-server-ip',
		defaultMessage: 'Direct server IP',
	},
})
</script>

<template>
	<div class="flex flex-col gap-6">
		<SettingsSourceHeader
			v-model="source"
			tab="java"
			:title="isRust ? formatMessage(messages.rustHeading) : formatMessage(messages.settingsHeading)"
		/>

		<div v-if="isRust" class="flex flex-col gap-6">
			<section class="flex flex-col">
				<h2 class="m-0 text-lg font-semibold text-contrast">
					{{ formatMessage(messages.graphicsApi) }}
				</h2>
				<div class="pt-3">
					<Chips
						:model-value="rustGraphicsApi"
						:items="['auto', 'vulkan', 'dx12']"
						:format-label="(value) => String(value)"
						@update:model-value="(value) => updateRustClient({ graphics_api: value as RustGraphicsApi })"
					/>
				</div>
			</section>
			<section class="flex flex-col">
				<h2 class="m-0 text-lg font-semibold text-contrast">
					{{ formatMessage(messages.renderDistance) }}
				</h2>
				<div class="pt-3">
					<Input
						id="rust-render-distance"
						:model-value="rustRenderDistance"
						type="number"
						autocomplete="off"
						wrapper-class="w-full"
						@update:model-value="(value) => updateRustClient({ render_distance: Number(value) })"
					/>
				</div>
			</section>
			<section class="flex flex-col">
				<h2 class="m-0 text-lg font-semibold text-contrast">
					{{ formatMessage(messages.directServerIp) }}
				</h2>
				<div class="pt-3">
					<Input
						id="rust-server-address"
						:model-value="rustServerAddress"
						placeholder="host:port"
						autocomplete="off"
						wrapper-class="w-full"
						@update:model-value="(value) => updateRustClient({ server_address: String(value ?? '') })"
					/>
				</div>
			</section>
		</div>

		<div
			v-else
			class="flex flex-col gap-6 transition-opacity"
			:class="{ 'opacity-60': source === 'app' }"
			:inert="source === 'app'"
		>
			<section class="flex flex-col">
				<h2 class="m-0 text-lg font-semibold text-contrast">
					{{ formatMessage(messages.javaMemory) }}
				</h2>
				<div class="pt-3">
					<MemorySlider
						id="max-memory"
						:model-value="javaSettings.memory ?? defaultMemory"
						:aria-label="formatMessage(messages.javaMemory)"
						@update:model-value="(value) => update({ memory: value })"
					/>
				</div>
			</section>

			<section class="flex flex-col">
				<div class="flex flex-col gap-1">
					<h2 class="m-0 text-lg font-semibold text-contrast">
						{{ formatMessage(messages.javaInstallation) }}
					</h2>
					<p v-if="recommendedJavaVersion" class="m-0 text-secondary">
						{{
							formatMessage(messages.recommendedJavaVersion, { version: recommendedJavaVersion })
						}}
					</p>
				</div>
				<div class="pt-3">
					<JavaSelector
						id="java-installation"
						:model-value="{ path: javaSettings.javaPath ?? defaultJavaPath }"
						:placeholder="formatMessage(messages.javaPathPlaceholder)"
						@update:model-value="(val) => update({ javaPath: val?.path ?? '' })"
					/>
				</div>
			</section>

			<section class="flex flex-col">
				<h2 class="m-0 text-lg font-semibold text-contrast">
					{{ formatMessage(messages.javaArguments) }}
				</h2>
				<div class="pt-3">
					<Input
						id="java-args"
						:model-value="javaArgs.model"
						autocomplete="off"
						:placeholder="formatMessage(messages.enterJavaArguments)"
						wrapper-class="w-full"
						@focus="javaArgs.onFocus"
						@blur="javaArgs.onBlur"
						@update:model-value="(value) => (javaArgs.model = String(value ?? ''))"
					/>
				</div>
			</section>

			<section class="flex flex-col">
				<h2 class="m-0 text-lg font-semibold text-contrast">
					{{ formatMessage(messages.javaEnvironmentVariables) }}
				</h2>
				<div class="pt-3">
					<Input
						id="env-vars"
						:model-value="envVars.model"
						autocomplete="off"
						:placeholder="formatMessage(messages.enterEnvironmentVariables)"
						wrapper-class="w-full"
						@focus="envVars.onFocus"
						@blur="envVars.onBlur"
						@update:model-value="(value) => (envVars.model = String(value ?? ''))"
					/>
				</div>
			</section>
		</div>
	</div>
</template>
