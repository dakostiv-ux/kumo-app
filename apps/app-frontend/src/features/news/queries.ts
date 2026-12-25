import type { NewsArticle } from '@modrinth/ui'
import { queryOptions } from '@tanstack/vue-query'

import news01 from '../../assets/news/news-01.png'
import news02 from '../../assets/news/news-02.png'
import news03 from '../../assets/news/news-03.png'
import news04 from '../../assets/news/news-04.png'
import releaseUpdate from '../../assets/news/release-update.png'
import voxelBackdrop from '../../assets/news/voxel-backdrop.png'
import voxelCube from '../../assets/news/voxel-cube.png'

const futureUpdatesBanner = `data:image/svg+xml,${encodeURIComponent(`<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1200 675">
  <image href="${voxelBackdrop}" width="1200" height="675" preserveAspectRatio="none"/>
  <image href="${voxelCube}" x="650" y="80" width="480" height="480" preserveAspectRatio="xMidYMid meet"/>
  <text x="80" y="240" font-family="Arial,sans-serif" font-size="88" font-weight="700" fill="#f2f5f3">Kumo app</text>
  <text x="80" y="345" font-family="Arial,sans-serif" font-size="54" font-weight="700" fill="#a6dfca">Майбутні оновлення</text>
  <text x="80" y="435" font-family="Arial,sans-serif" font-size="34" fill="#f2f5f3">Пошаровий інтерфейс та експериментальні функції</text>
</svg>`)}`

const articles: NewsArticle[] = [
	{
		path: '/hosting/manage',
		thumbnail: releaseUpdate,
		title: 'Kumo Hosting: усі сервери безкоштовні',
		summary:
			'Створюйте сервери на будь-якому тарифі Kumo Hosting без картки, оплати та підписки. Оберіть план і регіон, а потім підтвердьте створення.',
		date: '2026-12-25',
	},
	{
		path: '/friends',
		thumbnail: releaseUpdate,
		title: 'Оновлення Kumo app: живий авторадар і пошук друзів',
		summary:
			'Авторадар перевіряє онлайн-гравців на збережених серверах. Додавайте друзів із Kumo app та Minecraft Java з їхніми аватарами і скінами. Список друзів прив’язано до ігрового профілю.',
		date: '2026-12-26',
	},
	{
		path: '/friends',
		thumbnail: releaseUpdate,
		title: 'Оновлення Kumo app: друзі та вхід',
		summary:
			'У вкладці «Друзі» відображаються аватари з облікових записів Kumo. Список друзів прив’язано до ігрового профілю, а вхід став стабільнішим.',
		date: '2026-12-25',
	},
	{
		path: '/',
		thumbnail: news01,
		title: 'Оновлення Kumo app: усі версії Horizon',
		summary:
			'Завантажуйте та перемикайте підтримувані версії Minecraft Rust (Horizon), зокрема 26.3, 26.2, 26.1.2, 26.1.1, 26.1 та інші доступні релізи.',
		date: '2026-12-18',
	},
	{
		path: '/',
		thumbnail: news02,
		title: 'Оновлення Kumo app: інсталяція Minecraft Rust',
		summary:
			'Платформу Rust заблоковано в налаштуваннях інсталяції. Оновлено вибір підтримуваних версій Horizon.',
		date: '2026-12-18',
	},
	{
		path: '/',
		thumbnail: news03,
		title: 'Оновлення Kumo app: вкладка «Продуктивність»',
		summary:
			'Оновлено налаштування продуктивності та прибрано зайву позначку «Рекомендовано» біля фонового режиму.',
		date: '2026-12-18',
	},
	{
		path: '/',
		thumbnail: news04,
		title: 'Оновлення Kumo app: плавний інтерфейс і швидший запуск',
		summary:
			'Плавний інтерфейс 120+ FPS, прискорений запуск Minecraft і нативний рушій Minecraft Rust (Horizon).',
		date: '2026-12-18',
	},
	{
		path: '/',
		thumbnail: futureUpdatesBanner,
		title: 'Welcome to Kumo app: Майбутні оновлення',
		summary: 'Новини та оновлення Kumo app, пошаровий інтерфейс та експериментальні функції.',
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
