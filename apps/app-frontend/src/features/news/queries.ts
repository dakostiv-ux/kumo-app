import type { NewsArticle } from '@modrinth/ui'
import { queryOptions } from '@tanstack/vue-query'

const articles: NewsArticle[] = [
	{
		path: 'https://kumo.app/news',
		thumbnail: '',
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
