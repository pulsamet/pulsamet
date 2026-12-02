<script setup lang="ts">
import { Link } from '@inertiajs/vue3';
import AppButton from '../../components/AppButton.vue';
import AppCard from '../../components/AppCard.vue';
import EmptyState from '../../components/EmptyState.vue';
import AppLayout from '../../layouts/AppLayout.vue';

defineOptions({ layout: AppLayout });

defineProps<{
    sites: { id: number; name: string; domain: string; timezone: string; lastEventAt: string | null }[];
}>();

function formatLastEvent(value: string | null, timeZone: string) {
    if (value === null) {
        return 'Aucun événement reçu';
    }

    return `Dernier événement : ${new Date(value).toLocaleString('fr-FR', { dateStyle: 'medium', timeStyle: 'short', timeZone })}`;
}
</script>

<template>
    <div class="mb-6 flex items-center justify-between gap-4">
        <h1 class="text-2xl font-semibold">Sites</h1>
        <AppButton v-if="sites.length" href="/sites/create">Ajouter un site</AppButton>
    </div>

    <EmptyState
        v-if="!sites.length"
        title="Aucun site pour le moment"
        description="Ajoutez votre premier site pour commencer à mesurer son audience."
    >
        <AppButton href="/sites/create">Ajouter un site</AppButton>
    </EmptyState>

    <ul v-else class="space-y-3">
        <li v-for="site in sites" :key="site.id">
            <AppCard>
                <div class="flex items-center justify-between gap-4">
                    <div class="min-w-0">
                        <Link :href="`/sites/${site.id}/edit`" class="font-medium hover:text-accent">{{
                            site.name
                        }}</Link>
                        <p class="truncate text-sm text-muted">{{ site.domain }}</p>
                    </div>
                    <p class="shrink-0 text-right text-xs text-muted">
                        {{ formatLastEvent(site.lastEventAt, site.timezone) }}
                    </p>
                </div>
            </AppCard>
        </li>
    </ul>
</template>
