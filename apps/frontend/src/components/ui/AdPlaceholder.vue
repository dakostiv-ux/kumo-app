<template>
	<div class="wrapper relative mb-3 flex w-full justify-center rounded-2xl">
		<div
			class="kumo-promo relative flex max-h-[250px] min-h-[250px] min-w-[300px] max-w-[300px] flex-col overflow-hidden rounded-[inherit] border border-solid border-surface-4 p-4"
		>
			<div class="kumo-promo__glow" aria-hidden="true" />
			<div class="kumo-promo__header">
				<img
					src="~/assets/images/kumo-icon-dark.png"
					alt=""
					aria-hidden="true"
					class="kumo-promo__icon"
				/>
				<span class="kumo-promo__brand">Kumo app</span>
			</div>
			<p class="kumo-promo__text">Лаунчер для Minecraft: моди, шейдери й ресурспаки в один клік.</p>
			<a class="kumo-promo__button" href="/KumoApp-Setup.exe" download> Завантажити лаунчер </a>
		</div>
	</div>
</template>

<style lang="scss" scoped>
.kumo-promo {
	background:
		radial-gradient(120% 90% at 100% 0%, rgba(96, 165, 250, 0.38) 0%, rgba(37, 99, 235, 0) 55%),
		linear-gradient(155deg, #0b1222 0%, #101f3f 55%, #0a1120 100%);
	color: #fff;
	isolation: isolate;
}

.kumo-promo__glow {
	position: absolute;
	right: -40px;
	bottom: -60px;
	width: 180px;
	height: 180px;
	border-radius: 50%;
	background: rgba(37, 99, 235, 0.45);
	filter: blur(48px);
	pointer-events: none;
}

.kumo-promo__header {
	position: relative;
	display: flex;
	align-items: center;
	gap: 0.6rem;
}

.kumo-promo__icon {
	width: 2.25rem;
	height: 2.25rem;
	border-radius: 22%;
	object-fit: contain;
	box-shadow: 0 4px 14px rgba(0, 0, 0, 0.35);
}

.kumo-promo__brand {
	font-size: 1.1rem;
	font-weight: 800;
	letter-spacing: -0.02em;
}

.kumo-promo__text {
	position: relative;
	margin: 0.75rem 0 auto;
	font-size: 0.85rem;
	line-height: 1.45;
	color: #cbd5e1;
}

.kumo-promo__button {
	position: relative;
	display: flex;
	align-items: center;
	justify-content: center;
	width: 100%;
	padding: 0.55rem 1rem;
	border-radius: var(--radius-md);
	background: var(--color-brand);
	color: #fff;
	font-size: 0.875rem;
	font-weight: 600;
	text-decoration: none;
	transition: filter 0.15s ease;
}

.kumo-promo__button:hover {
	filter: brightness(1.1);
}
</style>

<style>
@media (max-width: 1024px) {
	.wrapper {
		display: none;
	}
}

.wrapper > * {
	box-shadow: var(--shadow-card);
}
</style>
