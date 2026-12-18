import type { NewsArticle } from '@modrinth/ui'
import { queryOptions } from '@tanstack/vue-query'

const performanceBanner = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1200 675">
  <defs>
    <linearGradient id="background" x2="1" y2="1">
      <stop stop-color="#0c493d"/>
      <stop offset="1" stop-color="#1b2526"/>
    </linearGradient>
  </defs>
  <rect width="1200" height="675" fill="url(#background)"/>
  <circle cx="1050" cy="110" r="280" fill="#2b7461" opacity=".24"/>
  <text x="600" y="310" text-anchor="middle" font-family="Arial,sans-serif" font-size="104" font-weight="700" fill="#f2f5f3">Kumo app</text>
  <text x="600" y="395" text-anchor="middle" font-family="Arial,sans-serif" font-size="42" fill="#a6dfca">Продуктивність</text>
</svg>`

const installationBanner = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1200 675">
  <defs>
    <linearGradient id="background" x2="1" y2="1">
      <stop stop-color="#0c493d"/>
      <stop offset="1" stop-color="#1b2526"/>
    </linearGradient>
  </defs>
  <rect width="1200" height="675" fill="url(#background)"/>
  <circle cx="1050" cy="110" r="280" fill="#2b7461" opacity=".24"/>
  <text x="600" y="275" text-anchor="middle" font-family="Arial,sans-serif" font-size="88" font-weight="700" fill="#f2f5f3">Kumo app</text>
  <text x="600" y="370" text-anchor="middle" font-family="Arial,sans-serif" font-size="48" font-weight="700" fill="#a6dfca">Minecraft Rust</text>
  <text x="600" y="435" text-anchor="middle" font-family="Arial,sans-serif" font-size="32" fill="#f2f5f3">Налаштування інсталяції</text>
</svg>`

const horizonBanner = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1200 675">
  <defs>
    <linearGradient id="sky" x2="1" y2="1">
      <stop stop-color="#0c493d"/>
      <stop offset="1" stop-color="#1b2526"/>
    </linearGradient>
  </defs>
  <rect width="1200" height="675" fill="url(#sky)"/>
  <circle cx="1050" cy="110" r="280" fill="#2b7461" opacity=".24"/>
  <text x="600" y="240" text-anchor="middle" font-family="Arial,sans-serif" font-size="88" font-weight="700" fill="#f2f5f3">Kumo app</text>
  <text x="600" y="345" text-anchor="middle" font-family="Arial,sans-serif" font-size="54" font-weight="700" fill="#a6dfca">Minecraft Rust · Horizon</text>
  <text x="600" y="435" text-anchor="middle" font-family="Arial,sans-serif" font-size="34" fill="#f2f5f3">26.3 · 26.2 · 26.1.2 · 26.1.1 · 26.1</text>
</svg>`

const articles: NewsArticle[] = [
	{
		path: '/',
		thumbnail: `data:image/svg+xml,${encodeURIComponent(horizonBanner)}`,
		title: 'Оновлення Kumo app: усі версії Horizon',
		summary:
			'Завантажуйте та перемикайте підтримувані версії Minecraft Rust (Horizon), зокрема 26.3, 26.2, 26.1.2, 26.1.1, 26.1 та інші доступні релізи.',
		date: '2026-12-18',
	},
	{
		path: '/',
		thumbnail: `data:image/svg+xml,${encodeURIComponent(installationBanner)}`,
		title: 'Оновлення Kumo app: інсталяція Minecraft Rust',
		summary:
			'Платформу Rust заблоковано в налаштуваннях інсталяції. Оновлено вибір підтримуваних версій Horizon.',
		date: '2026-12-18',
	},
	{
		path: '/',
		thumbnail: `data:image/svg+xml,${encodeURIComponent(performanceBanner)}`,
		title: 'Оновлення Kumo app: вкладка «Продуктивність»',
		summary:
			'Оновлено налаштування продуктивності та прибрано зайву позначку «Рекомендовано» біля фонового режиму.',
		date: '2026-12-18',
	},
	{
		path: '/',
		thumbnail:
			'data:image/svg+xml,%3Csvg xmlns=%22http://www.w3.org/2000/svg%22 viewBox=%220 0 1200 675%22%3E%3Cdefs%3E%3ClinearGradient id=%22g%22 x1=%220%22 y1=%220%22 x2=%221%22 y2=%221%22%3E%3Cstop stop-color=%22%230c493d%22/%3E%3Cstop offset=%221%22 stop-color=%22%231b2526%22/%3E%3C/linearGradient%3E%3C/defs%3E%3Crect width=%221200%22 height=%22675%22 fill=%22url(%23g)%22/%3E%3Ctext x=%22600%22 y=%22325%22 text-anchor=%22middle%22 dominant-baseline=%22middle%22 font-family=%22Arial,sans-serif%22 font-size=%22104%22 font-weight=%22700%22 fill=%22%23f2f5f3%22%3EKumo app%3C/text%3E%3C/svg%3E',
		title: 'Оновлення Kumo app: плавний інтерфейс і швидший запуск',
		summary:
			'Плавний інтерфейс 120+ FPS, прискорений запуск Minecraft і нативний рушій Minecraft Rust (Horizon).',
		date: '2026-12-18',
	},
	{
		path: '/',
		thumbnail:
			'data:image/svg+xml,%3Csvg xmlns=%22http://www.w3.org/2000/svg%22 viewBox=%220 0 1200 675%22%3E%3Cdefs%3E%3ClinearGradient id=%22g%22 x1=%220%22 y1=%220%22 x2=%221%22 y2=%221%22%3E%3Cstop stop-color=%22%230c493d%22/%3E%3Cstop offset=%221%22 stop-color=%22%231b2526%22/%3E%3C/linearGradient%3E%3C/defs%3E%3Crect width=%221200%22 height=%22675%22 fill=%22url(%23g)%22/%3E%3Ccircle cx=%22960%22 cy=%22140%22 r=%22280%22 fill=%22%232b7461%22 opacity=%22.24%22/%3E%3Ctext x=%22600%22 y=%22325%22 text-anchor=%22middle%22 dominant-baseline=%22middle%22 font-family=%22Arial,sans-serif%22 font-size=%22104%22 font-weight=%22700%22 fill=%22%23f2f5f3%22%3EKumo app%3C/text%3E%3C/svg%3E',
		title: 'Welcome to Kumo app',
		summary: 'News and updates from Kumo app.',
		date: '2026-12-18',
	},
]

export const newsKeys = {
	articles: ['news', 'articles'] as const,
}

export function newsArticlesQueryOptions() {
	return queryOptions({
		queryKey: newsKeys.articles,
		queryFn: async (): Promise<NewsArticle[]> => articles,
		staleTime: Infinity,
		retry: false,
		refetchOnMount: false,
		refetchOnWindowFocus: false,
		refetchOnReconnect: false,
	})
}
