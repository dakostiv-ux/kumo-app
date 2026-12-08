<template>
	<span class="kumo-logo-icon">
		<img
			class="kumo-logo-icon__img kumo-logo-icon__img--dark"
			src="~/assets/images/kumo-icon-dark.png"
			alt=""
		/>
		<img
			class="kumo-logo-icon__img kumo-logo-icon__img--light"
			src="~/assets/images/kumo-icon-light.png"
			alt=""
		/>
	</span>
</template>

<style lang="scss" scoped>
.kumo-logo-icon {
	display: inline-flex;
	flex: none;
}

.kumo-logo-icon__img {
	width: 1.25em;
	height: 1.25em;
	border-radius: 22%;
	object-fit: contain;
}

.kumo-logo-icon__img--light {
	display: none;
}
</style>
