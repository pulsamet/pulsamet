<script setup lang="ts">
import { router } from '@inertiajs/vue3';
import AppButton from './AppButton.vue';
import EmptyState from './EmptyState.vue';
</script>

<template>
    <EmptyState
        title="Les statistiques sont momentanément indisponibles"
        description="La base d'analyse ne répond pas. Réessayez dans quelques instants."
    >
        <AppButton variant="secondary" @click="router.reload()">Réessayer</AppButton>
    </EmptyState>
</template>
