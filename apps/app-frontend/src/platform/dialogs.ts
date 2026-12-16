import { open } from '@tauri-apps/plugin-dialog'

export async function pickDirectory(title: string): Promise<string | null> {
	const directory = await open({ multiple: false, directory: true, title })
	return typeof directory === 'string' ? directory : null
}

export function pickFile(extensions?: string[]): Promise<string | null> {
	return open({
		multiple: false,
		directory: false,
		filters: extensions?.length
			? [{ name: 'Files', extensions }]
			: undefined,
	})
}
