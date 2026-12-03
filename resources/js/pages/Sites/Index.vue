<script setup lang="ts">
import EmptyState from '@/components/EmptyState.vue';
import { Button } from '@/components/ui/button';
import { Card, CardContent } from '@/components/ui/card';
import AppLayout from '@/layouts/AppLayout.vue';
import { Link } from '@inertiajs/vue3';
import { Plus } from '@lucide/vue';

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
    <div class="flex items-center justify-between gap-4">
        <h1 class="text-2xl font-semibold">Sites</h1>
        <Button v-if="sites.length" as-child>
            <Link href="/sites/create"><Plus /> Ajouter un site</Link>
        </Button>
    </div>

    <EmptyState
        v-if="!sites.length"
        title="Aucun site pour le moment"
        description="Ajoutez votre premier site pour commencer à mesurer son audience."
    >
        <Button as-child>
            <Link href="/sites/create"><Plus /> Ajouter un site</Link>
        </Button>
    </EmptyState>

    <ul v-else class="space-y-3">
        <li v-for="site in sites" :key="site.id">
            <Card class="transition hover:ring-primary/50">
                <CardContent class="flex items-center justify-between gap-4">
                    <div class="min-w-0">
                        <Link :href="`/sites/${site.id}/edit`" class="font-medium hover:text-primary">{{
                            site.name
                        }}</Link>
                        <p class="truncate text-sm text-muted-foreground">{{ site.domain }}</p>
                    </div>
                    <p class="shrink-0 text-right text-xs text-muted-foreground">
                        {{ formatLastEvent(site.lastEventAt, site.timezone) }}
                    </p>
                </CardContent>
            </Card>
        </li>
    </ul>
</template>
