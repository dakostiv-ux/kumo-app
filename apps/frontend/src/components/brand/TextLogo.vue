<template>
	<span class="kumo-logo">
		<img
			class="kumo-logo__icon kumo-logo__icon--dark"
			src="~/assets/images/kumo-icon-dark.png"
			alt=""
			aria-hidden="true"
		/>
		<img
			class="kumo-logo__icon kumo-logo__icon--light"
			src="~/assets/images/kumo-icon-light.png"
			alt=""
			aria-hidden="true"
		/>
		<span class="kumo-logo__wordmark">Kumo app</span>
	</span>
</template>

<style lang="scss" scoped>
.kumo-logo {
	display: inline-flex;
	align-items: center;
	gap: 0.5em;
}

.kumo-logo__icon {
	display: block;
	height: 100%;
	width: auto;
	border-radius: 22%;
}

.kumo-logo__icon--light {
	display: none;
}

.kumo-logo__wordmark {
	font-size: 1.15em;
	font-weight: 800;
	letter-spacing: -0.02em;
	line-height: 1;
	white-space: nowrap;
}
</style>
