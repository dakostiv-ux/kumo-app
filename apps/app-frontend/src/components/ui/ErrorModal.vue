<script setup>
import {
	CheckIcon,
	DropdownIcon,
	FolderOpenIcon,
	HammerIcon,
	LogInIcon,
	TextSearchIcon,
	UpdatedIcon,
	WrenchIcon,
	XIcon,
} from '@modrinth/assets'
import {
	Button,
	ButtonLink,
	Collapsible,
	defineMessages,
	injectNotificationManager,
	useVIntl,
} from '@modrinth/ui'
import { computed, ref } from 'vue'

import { ChatIcon } from '@/assets/icons'
import ModalWrapper from '@/components/ui/modal/ModalWrapper.vue'
import { handleSevereError } from '@/composables/use-error.js'
import { login as login_flow, set_default_user } from '@/helpers/auth.js'
import { install_existing_instance } from '@/helpers/install'
import { cancel_directory_change } from '@/helpers/settings.ts'
import { showAppDbBackupsFolder } from '@/helpers/utils.js'
import { openExternalUrl } from '@/platform/external-links'
import { useCopyAsPaste } from '@/shared/composables/use-copy-as-paste'

const { handleError } = injectNotificationManager()
const copyAsPaste = useCopyAsPaste()
const { formatMessage } = useVIntl()

const messages = defineMessages({
	inspectDebugInfo: {
		id: 'app.error.inspect-debug-info',
		defaultMessage: 'Inspect debug info',
	},
	copiedDebugInfo: {
		id: 'app.error.copied-debug-info',
		defaultMessage: 'Copied',
	},
	openBackupsFolder: {
		id: 'app.error.state-init.open-backups-folder',
		defaultMessage: 'Open backups folder',
	},
	titleGeneric: {
		id: 'app.error.title.generic',
		defaultMessage: 'An error occurred',
	},
	titleMinecraftAuth: {
		id: 'app.error.title.minecraft-auth',
		defaultMessage: 'Unable to sign in to Minecraft',
	},
	titleDirectoryMove: {
		id: 'app.error.title.directory-move',
		defaultMessage: 'Could not change app directory',
	},
	titleNoLoader: {
		id: 'app.error.title.no-loader',
		defaultMessage: 'No loader selected',
	},
	titleStateInit: {
		id: 'app.error.title.state-init',
		defaultMessage: 'Error initializing Kumo app',
	},
	networkIssues: {
		id: 'app.error.minecraft-auth.network-issues',
		defaultMessage: 'Network issues',
	},
	networkBodyPrefix: {
		id: 'app.error.minecraft-auth.network-body-prefix',
		defaultMessage:
			'It looks like there were issues with the Kumo app connecting to the Microsoft servers. This is often the result of a poor connection, so we recommend trying again to see if it works. If issues continue to persist, follow the steps in ',
	},
	supportArticle: {
		id: 'app.error.minecraft-auth.support-article',
		defaultMessage: 'our support article',
	},
	networkBodySuffix: {
		id: 'app.error.minecraft-auth.network-body-suffix',
		defaultMessage: ' to troubleshoot.',
	},
	hostsBodyPrefix: {
		id: 'app.error.minecraft-auth.hosts-body-prefix',
		defaultMessage:
			'The Kumo app tried to connect to Microsoft / Xbox / Minecraft services, but the remote server rejected the connection. This may indicate that these services are blocked by the hosts file. Please visit ',
	},
	hostsBodySuffix: {
		id: 'app.error.minecraft-auth.hosts-body-suffix',
		defaultMessage: ' for steps on how to fix the issue.',
	},
	tryAnotherHeading: {
		id: 'app.error.minecraft-auth.try-another-heading',
		defaultMessage: 'Try another Microsoft account',
	},
	tryAnotherBody: {
		id: 'app.error.minecraft-auth.try-another-body',
		defaultMessage:
			'Double check that you signed in with the right account. You may own Minecraft on a different Microsoft account.',
	},
	tryAnotherAccount: {
		id: 'app.error.minecraft-auth.try-another-account',
		defaultMessage: 'Try another account',
	},
	gamePassHeading: {
		id: 'app.error.minecraft-auth.game-pass-heading',
		defaultMessage: 'Using PC Game Pass, coming from Bedrock, or just bought the game?',
	},
	gamePassPrefix: {
		id: 'app.error.minecraft-auth.game-pass-prefix',
		defaultMessage: 'Try signing in with the ',
	},
	officialLauncher: {
		id: 'app.error.minecraft-auth.official-launcher',
		defaultMessage: 'official Minecraft Launcher',
	},
	gamePassSuffix: {
		id: 'app.error.minecraft-auth.game-pass-suffix',
		defaultMessage: ' first. Once done, come back here and sign in!',
	},
	tryAgain: {
		id: 'app.error.minecraft-auth.try-again',
		defaultMessage: 'Try signing in again',
	},
	permissionsHeading: {
		id: 'app.error.directory-move.permissions-heading',
		defaultMessage: 'Change directory permissions',
	},
	permissionsBody: {
		id: 'app.error.directory-move.permissions-body',
		defaultMessage:
			'It looks like the Kumo app is unable to write to the directory you selected. Please adjust the permissions of the directory and try again or cancel the directory change.',
	},
	noSpaceHeading: {
		id: 'app.error.directory-move.no-space-heading',
		defaultMessage: 'Not enough space',
	},
	noSpaceBody: {
		id: 'app.error.directory-move.no-space-body',
		defaultMessage:
			'It looks like there is not enough space on the disk containing the directory you selected. Please free up some space and try again or cancel the directory change.',
	},
	directoryMoveBody: {
		id: 'app.error.directory-move.body',
		defaultMessage:
			'The Kumo app is unable to migrate to the new directory you selected. Please contact support for help or cancel the directory change.',
	},
	retryDirectoryChange: {
		id: 'app.error.directory-move.retry',
		defaultMessage: 'Retry directory change',
	},
	cancelDirectoryChangeLabel: {
		id: 'app.error.directory-move.cancel',
		defaultMessage: 'Cancel directory change',
	},
	stateInitBody: {
		id: 'app.error.state-init.body',
		defaultMessage:
			'Kumo app failed to load correctly. This may be because of a corrupted file, or because the app is missing crucial files.',
	},
	stateInitFixesIntro: {
		id: 'app.error.state-init.fixes-intro',
		defaultMessage: 'You may be able to fix it through one of the following ways:',
	},
	stateInitFixInternet: {
		id: 'app.error.state-init.fix-internet',
		defaultMessage: 'Ensuring you are connected to the internet, then try restarting the app.',
	},
	stateInitFixRedownload: {
		id: 'app.error.state-init.fix-redownload',
		defaultMessage: 'Redownloading the app.',
	},
	noLoaderBody: {
		id: 'app.error.no-loader.body',
		defaultMessage: 'The Kumo app failed to find the loader version for this instance.',
	},
	noLoaderFix: {
		id: 'app.error.no-loader.fix',
		defaultMessage:
			'To resolve this, you need to repair the instance. Click the button below to do so.',
	},
	repairInstance: {
		id: 'app.error.no-loader.repair',
		defaultMessage: 'Repair instance',
	},
	debugHelpPrefix: {
		id: 'app.error.debug-help-prefix',
		defaultMessage: 'If nothing is working and you need help, visit ',
	},
	supportPage: {
		id: 'app.error.support-page',
		defaultMessage: 'our support page',
	},
	debugHelpSuffix: {
		id: 'app.error.debug-help-suffix',
		defaultMessage:
			' and start a chat using the widget in the bottom right and we will be more than happy to assist! Make sure to provide the following debug information to the agent:',
	},
	getSupport: {
		id: 'app.error.get-support',
		defaultMessage: 'Get support',
	},
	close: {
		id: 'app.error.close',
		defaultMessage: 'Close',
	},
	debugInformation: {
		id: 'app.error.debug-information',
		defaultMessage: 'Debug information',
	},
	noErrorMessage: {
		id: 'app.error.no-message',
		defaultMessage: 'No error message.',
	},
})

const errorModal = ref()
const error = ref()
const closable = ref(true)
const errorCollapsed = ref(false)

const title = ref(messages.titleGeneric)
const errorType = ref('unknown')
const supportLink = ref('https://support.modrinth.com')
const metadata = ref({})

defineExpose({
	async show(errorVal, context, canClose = true, source = null) {
		console.log(errorVal, context, canClose, source)
		closable.value = canClose

		if (errorVal.code?.startsWith('minecraft_auth_')) {
			title.value = messages.titleMinecraftAuth
			errorType.value = 'minecraft_auth'
			supportLink.value =
				'https://support.modrinth.com/en/articles/9038231-minecraft-sign-in-issues'

			if (errorVal.code === 'minecraft_auth_network') {
				metadata.value.network = true
			}
			if (errorVal.code === 'minecraft_auth_connection_refused') {
				metadata.value.hostsFile = true
			}
		} else if (errorVal.code?.startsWith('directory_move_')) {
			title.value = messages.titleDirectoryMove
			errorType.value = 'directory_move'
			supportLink.value = 'https://support.modrinth.com'

			if (errorVal.code === 'directory_move_permission_denied') {
				metadata.value.readOnly = true
			}

			if (errorVal.code === 'directory_move_no_space') {
				metadata.value.notEnoughSpace = true
			}
		} else if (errorVal.code === 'no_loader_version') {
			title.value = messages.titleNoLoader
			errorType.value = 'no_loader_version'
			supportLink.value = 'https://support.modrinth.com'
			metadata.value.instanceId = context.instanceId
		} else if (source === 'state_init') {
			title.value = messages.titleStateInit
			errorType.value = 'state_init'
			supportLink.value = 'https://support.modrinth.com'
		} else {
			title.value = messages.titleGeneric
			errorType.value = 'unknown'
			supportLink.value = 'https://support.modrinth.com'
			metadata.value = {}
		}

		error.value = errorVal
		errorModal.value.show()
	},
})

const loadingMinecraft = ref(false)
async function loginMinecraft() {
	try {
		loadingMinecraft.value = true
		const loggedIn = await login_flow()

		if (loggedIn) {
			await set_default_user(loggedIn.profile.id).catch(handleError)
		}

		loadingMinecraft.value = false
		errorModal.value.hide()
	} catch (err) {
		loadingMinecraft.value = false
		handleSevereError(err)
	}
}

async function cancelDirectoryChange() {
	try {
		await cancel_directory_change()
		window.location.reload()
	} catch (err) {
		handleError(err)
	}
}

function retryDirectoryChange() {
	window.location.reload()
}

async function openDbBackupsFolder() {
	await showAppDbBackupsFolder().catch(handleError)
}

const loadingRepair = ref(false)
async function repairInstance() {
	loadingRepair.value = true
	try {
		await install_existing_instance(metadata.value.instanceId, false)
		errorModal.value.hide()
	} catch (err) {
		handleSevereError(err)
	}
	loadingRepair.value = false
}

const hasDebugInfo = computed(
	() =>
		errorType.value === 'directory_move' ||
		errorType.value === 'minecraft_auth' ||
		errorType.value === 'state_init' ||
		errorType.value === 'no_loader_version',
)

const debugInfo = computed(
	() => error.value.message ?? error.value ?? formatMessage(messages.noErrorMessage),
)

const copied = ref(false)
const copying = ref(false)

async function inspectDebugInfo(text) {
	copying.value = true
	try {
		const url = await copyAsPaste(text)
		if (url) await openExternalUrl(url)
	} finally {
		copying.value = false
	}
	copied.value = true
	setTimeout(() => {
		copied.value = false
	}, 3000)
}
</script>

<template>
	<ModalWrapper ref="errorModal" :header="formatMessage(title)" :closable="closable">
		<div class="modal-body max-w-[550px]">
			<div class="markdown-body">
				<template v-if="errorType === 'minecraft_auth'">
					<template v-if="metadata.network">
						<h3>{{ formatMessage(messages.networkIssues) }}</h3>
						<p>
							{{ formatMessage(messages.networkBodyPrefix) }}
							<a
								href="https://support.modrinth.com/en/articles/9038231-minecraft-sign-in-issues#h_e71a5f805f"
							>
								{{ formatMessage(messages.supportArticle) }}
							</a>
							{{ formatMessage(messages.networkBodySuffix) }}
						</p>
					</template>
					<template v-else-if="metadata.hostsFile">
						<h3>{{ formatMessage(messages.networkIssues) }}</h3>
						<p>
							{{ formatMessage(messages.hostsBodyPrefix) }}
							<a
								href="https://support.modrinth.com/en/articles/9038231-minecraft-sign-in-issues#h_d694a29256"
							>
								{{ formatMessage(messages.supportArticle) }}
							</a>
							{{ formatMessage(messages.hostsBodySuffix) }}
						</p>
					</template>
					<template v-else>
						<h3>{{ formatMessage(messages.tryAnotherHeading) }}</h3>
						<p>{{ formatMessage(messages.tryAnotherBody) }}</p>
						<div class="cta-button">
							<button class="btn btn-primary" :disabled="loadingMinecraft" @click="loginMinecraft">
								<LogInIcon /> {{ formatMessage(messages.tryAnotherAccount) }}
							</button>
						</div>
						<h3>{{ formatMessage(messages.gamePassHeading) }}</h3>
						<p>
							{{ formatMessage(messages.gamePassPrefix) }}
							<a href="https://www.minecraft.net/en-us/download">{{
								formatMessage(messages.officialLauncher)
							}}</a>
							{{ formatMessage(messages.gamePassSuffix) }}
						</p>
					</template>
					<div class="cta-button">
						<button class="btn btn-primary" :disabled="loadingMinecraft" @click="loginMinecraft">
							<LogInIcon /> {{ formatMessage(messages.tryAgain) }}
						</button>
					</div>
				</template>
				<template v-if="errorType === 'directory_move'">
					<template v-if="metadata.readOnly">
						<h3>{{ formatMessage(messages.permissionsHeading) }}</h3>
						<p>{{ formatMessage(messages.permissionsBody) }}</p>
					</template>
					<template v-else-if="metadata.notEnoughSpace">
						<h3>{{ formatMessage(messages.noSpaceHeading) }}</h3>
						<p>{{ formatMessage(messages.noSpaceBody) }}</p>
					</template>
					<template v-else>
						<p>{{ formatMessage(messages.directoryMoveBody) }}</p>
					</template>

					<div class="cta-button">
						<button class="btn" @click="retryDirectoryChange">
							<UpdatedIcon /> {{ formatMessage(messages.retryDirectoryChange) }}
						</button>
						<button class="btn btn-danger" @click="cancelDirectoryChange">
							<XIcon /> {{ formatMessage(messages.cancelDirectoryChangeLabel) }}
						</button>
					</div>
				</template>
				<template v-else-if="errorType === 'state_init'">
					<p>{{ formatMessage(messages.stateInitBody) }}</p>
					<p>{{ formatMessage(messages.stateInitFixesIntro) }}</p>
					<ul>
						<li>{{ formatMessage(messages.stateInitFixInternet) }}</li>
						<li>{{ formatMessage(messages.stateInitFixRedownload) }}</li>
					</ul>
				</template>
				<template v-else-if="errorType === 'no_loader_version'">
					<p>{{ formatMessage(messages.noLoaderBody) }}</p>
					<p>{{ formatMessage(messages.noLoaderFix) }}</p>
					<div class="cta-button">
						<button class="btn btn-primary" :disabled="loadingRepair" @click="repairInstance">
							<HammerIcon /> {{ formatMessage(messages.repairInstance) }}
						</button>
					</div>
				</template>
				<template v-else>
					{{ debugInfo }}
				</template>
				<template v-if="hasDebugInfo">
					<div class="w-full h-[1px] bg-surface-5 mb-3"></div>
					<p>
						{{ formatMessage(messages.debugHelpPrefix) }}
						<a :href="supportLink">{{ formatMessage(messages.supportPage) }}</a>
						{{ formatMessage(messages.debugHelpSuffix) }}
					</p>
				</template>
			</div>
			<div class="flex items-center gap-2">
				<ButtonLink :href="supportLink" @click="errorModal.hide()"
					><ChatIcon /> {{ formatMessage(messages.getSupport) }}</ButtonLink
				>
				<Button v-if="closable" @click="errorModal.hide()"
					><XIcon /> {{ formatMessage(messages.close) }}</Button
				>
			</div>
			<template v-if="hasDebugInfo">
				<div class="flex flex-col gap-2">
					<div class="w-full h-[1px] bg-surface-5"></div>

					<div class="overflow-clip">
						<button
							class="flex items-center justify-between w-full bg-transparent border-0 py-4 cursor-pointer"
							@click="errorCollapsed = !errorCollapsed"
						>
							<span class="flex items-center gap-2 text-contrast font-extrabold m-0">
								<WrenchIcon class="h-4 w-4" />
								{{ formatMessage(messages.debugInformation) }}
							</span>
							<DropdownIcon
								class="h-5 w-5 text-secondary transition-transform"
								:class="{ 'rotate-180': !errorCollapsed }"
							/>
						</button>
						<Collapsible :collapsed="errorCollapsed">
							<div class="p-3 bg-surface-2 rounded-2xl text-xs flex flex-col gap-3 max-w-full">
								<div
									class="m-0 p-0 rounded-none bg-transparent text-sm font-mono break-words overflow-auto"
								>
									{{ debugInfo }}
									<button class="btn" @click="openDbBackupsFolder">
										<FolderOpenIcon aria-hidden="true" />
										{{ formatMessage(messages.openBackupsFolder) }}
									</button>
								</div>
								<Button
									type="outlined"
									size="xs"
									class="w-fit"
									:disabled="copied || copying"
									@click="inspectDebugInfo(debugInfo)"
								>
									<CheckIcon v-if="copied" />
									<TextSearchIcon v-else />
									{{ formatMessage(copied ? messages.copiedDebugInfo : messages.inspectDebugInfo) }}
								</Button>
							</div>
						</Collapsible>
					</div>
				</div>
			</template>
		</div>
	</ModalWrapper>
</template>

<style>
.light-mode {
	--color-orange-bg: rgba(255, 163, 71, 0.2);
}

.dark-mode,
.oled-mode {
	--color-orange-bg: rgba(224, 131, 37, 0.2);
}
</style>

<style scoped lang="scss">
.cta-button {
	display: flex;
	align-items: center;
	justify-content: center;
	padding: 0.5rem;
	gap: 0.5rem;
}

.warning-banner {
	display: flex;
	flex-direction: column;
	gap: 0.5rem;
	padding: var(--gap-lg);
	background-color: var(--color-orange-bg);
	border: 2px solid var(--color-orange);
	border-radius: var(--radius-md);
	margin-bottom: 1rem;
}

.warning-banner__title {
	display: flex;
	align-items: center;
	gap: 0.5rem;
	font-weight: 700;

	svg {
		color: var(--color-orange);
		height: 1.5rem;
		width: 1.5rem;
	}
}

.modal-body {
	display: flex;
	flex-direction: column;
	gap: var(--gap-md);
}

.markdown-body {
	overflow: auto;
}
</style>
