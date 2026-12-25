<template>
	<LauncherSignInScreen v-if="launcherFlow" />
	<KumoSignIn v-else mode="sign-in" />
</template>

<script setup lang="ts">
import { computed } from 'vue'

import KumoSignIn from '@/components/ui/auth/KumoSignIn.vue'
import LauncherSignInScreen from '@/components/ui/auth/screens/LauncherSignInScreen.vue'
import { useAuthRoute } from '@/composables/auth-modal.ts'
import { isKumoLauncherQuery } from '@/composables/kumo-auth'

const authRoute = useAuthRoute()
const launcherFlow = computed(
	() => authRoute.query.launcher !== undefined && !isKumoLauncherQuery(authRoute.query),
)
</script>
