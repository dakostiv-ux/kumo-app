const { invoke } = window.__TAURI__.core
const { getCurrentWindow } = window.__TAURI__.window
const { listen } = window.__TAURI__.event
const { open } = window.__TAURI__.dialog

const appWindow = getCurrentWindow()

const screens = {
	install: document.getElementById('screen-install'),
	progress: document.getElementById('screen-progress'),
	done: document.getElementById('screen-done'),
}

const installPath = document.getElementById('install-path')
const installButton = document.getElementById('install-btn')
const installError = document.getElementById('install-error')
const pickButton = document.getElementById('pick-folder')
const desktopShortcut = document.getElementById('desktop-shortcut')
const launchAfter = document.getElementById('launch-after')
const progressFill = document.getElementById('progress-fill')
const progressStage = document.getElementById('progress-stage')
const progressPercent = document.getElementById('progress-percent')
const donePath = document.getElementById('done-path')
const launchButton = document.getElementById('launch-btn')
const launchError = document.getElementById('launch-error')

let installDir = ''
let installing = false

function showScreen(name) {
	for (const [key, element] of Object.entries(screens)) {
		element.hidden = key !== name
	}
}

function setInstallDir(path) {
	installDir = path
	installPath.textContent = path
	installPath.title = path
}

function setProgress(percent, stage) {
	progressFill.style.width = `${percent}%`
	progressPercent.textContent = `${percent}%`
	if (stage) {
		progressStage.textContent = stage
	}
}

document.getElementById('win-minimize').addEventListener('click', () => appWindow.minimize())
document.getElementById('win-maximize').addEventListener('click', () => appWindow.toggleMaximize())
document.getElementById('win-close').addEventListener('click', () => appWindow.close())
document.getElementById('close-btn').addEventListener('click', () => appWindow.close())

invoke('default_install_dir')
	.then(setInstallDir)
	.catch((error) => {
		installError.textContent = String(error)
		installError.hidden = false
	})

pickButton.addEventListener('click', async () => {
	try {
		const selected = await open({
			directory: true,
			multiple: false,
			defaultPath: installDir,
			title: 'Оберіть папку встановлення',
		})
		if (typeof selected === 'string' && selected.length > 0) {
			setInstallDir(selected)
		}
	} catch (error) {
		installError.textContent = String(error)
		installError.hidden = false
	}
})

listen('install-progress', (event) => {
	setProgress(event.payload.percent, event.payload.stage)
})

function showDone() {
	donePath.textContent = installDir
	launchError.hidden = true
	showScreen('done')
}

installButton.addEventListener('click', async () => {
	if (installing) {
		return
	}
	installing = true
	installButton.disabled = true
	installError.hidden = true
	setProgress(0, 'Підготовка...')
	showScreen('progress')
	try {
		await invoke('install', {
			dir: installDir,
			desktopShortcut: desktopShortcut.checked,
			launchAfter: launchAfter.checked,
		})
		showDone()
	} catch (error) {
		installing = false
		installButton.disabled = false
		showScreen('install')
		installError.textContent = String(error)
		installError.hidden = false
	}
})

launchButton.addEventListener('click', async () => {
	launchButton.disabled = true
	try {
		await invoke('launch_app', { dir: installDir })
		setTimeout(() => appWindow.close(), 700)
	} catch (error) {
		launchButton.disabled = false
		launchError.textContent = String(error)
		launchError.hidden = false
	}
})
