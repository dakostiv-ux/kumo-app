<template>
	<span class="kumo-animated-logo">
		<img
			class="kumo-animated-logo__icon kumo-animated-logo__icon--dark"
			src="~/assets/images/kumo-icon-dark.png"
			alt=""
			aria-hidden="true"
		/>
		<img
			class="kumo-animated-logo__icon kumo-animated-logo__icon--light"
			src="~/assets/images/kumo-icon-light.png"
			alt=""
			aria-hidden="true"
		/>
	</span>
</template>

<style lang="scss" scoped>
.kumo-animated-logo {
	display: block;
	width: 100%;
	height: 100%;
}

.kumo-animated-logo__icon {
	display: block;
	width: 100%;
	height: 100%;
	object-fit: contain;
	border-radius: 22%;
}

.kumo-animated-logo__icon--light {
	display: none;
}
</style>
