<script setup lang="ts">
import { useFormatDateTime } from '../../composables'
import AutoLink from '../base/AutoLink.vue'

const formatDate = useFormatDateTime({ dateStyle: 'long' })
const fallbackThumbnail =
	'data:image/svg+xml,%3Csvg xmlns=%22http://www.w3.org/2000/svg%22 viewBox=%220 0 1200 675%22%3E%3Cdefs%3E%3ClinearGradient id=%22g%22 x1=%220%22 y1=%220%22 x2=%221%22 y2=%221%22%3E%3Cstop stop-color=%22%230c493d%22/%3E%3Cstop offset=%221%22 stop-color=%22%231b2526%22/%3E%3C/linearGradient%3E%3C/defs%3E%3Crect width=%221200%22 height=%22675%22 fill=%22url(%23g)%22/%3E%3Ctext x=%22600%22 y=%22345%22 text-anchor=%22middle%22 font-family=%22Arial,sans-serif%22 font-size=%22104%22 font-weight=%22700%22 fill=%22%23f2f5f3%22%3EKumo app%3C/text%3E%3C/svg%3E'

export interface Article {
	path: string
	thumbnail: string
	title: string
	summary: string
	date: string
}

defineProps<{
	article: Article
}>()
</script>

<template>
	<AutoLink
		:to="article.path"
		class="active:scale-[0.99]! group flex flex-col transition-all ease-in-out hover:brightness-125 cursor-pointer"
	>
		<article class="flex h-full grow flex-col gap-4">
			<img
				:src="article.thumbnail"
				@error="($event.target as HTMLImageElement).src = fallbackThumbnail"
				class="aspect-video w-full rounded-xl border-[1px] border-solid border-button-border object-cover"
			/>
			<div class="flex grow flex-col gap-2">
				<h3 class="m-0 text-base leading-tight group-hover:underline">
					{{ article.title }}
				</h3>
				<p v-if="article.summary" class="m-0 text-sm leading-tight text-primary">
					{{ article.summary }}
				</p>
				<div class="mt-auto text-sm text-secondary">
					{{ formatDate(article.date) }}
				</div>
			</div>
		</article>
	</AutoLink>
</template>
