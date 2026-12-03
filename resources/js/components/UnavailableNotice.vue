<script setup lang="ts">
import { router } from '@inertiajs/vue3';
import EmptyState from '@/components/EmptyState.vue';
import { Button } from '@/components/ui/button';
</script>

<template>
    <EmptyState
        title="Les statistiques sont momentanément indisponibles"
        description="La base d'analyse ne répond pas. Réessayez dans quelques instants."
    >
        <Button variant="secondary" @click="router.reload()">Réessayer</Button>
    </EmptyState>
</template>
