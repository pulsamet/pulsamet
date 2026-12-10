<script setup lang="ts">
import EmptyState from '@/components/EmptyState.vue';
import { Button } from '@/components/ui/button';
import AppLayout from '@/layouts/AppLayout.vue';
import { Link, usePage } from '@inertiajs/vue3';
import type { SharedProps } from '@/types';
import { ChevronRight, Plus } from '@lucide/vue';
import { computed } from 'vue';

defineOptions({ layout: AppLayout });

defineProps<{
    sites: {
        id: number;
        name: string;
        domain: string;
        timezone: string;
        lastEventAt: string | null;
        canManage: boolean;
        checklist: { done: number; total: number } | null;
    }[];
}>();

const isAdmin = computed(() => usePage<SharedProps>().props.auth.user?.isAdmin ?? false);

function formatLastEvent(value: string | null, timeZone: string) {
    if (value === null) {
        return 'En attente du premier événement';
    }

    return `Actif le ${new Date(value).toLocaleString('fr-FR', { dateStyle: 'medium', timeStyle: 'short', timeZone })}`;
}
</script>

<template>
    <header class="flex items-center justify-between gap-4">
        <div>
            <h1 class="text-xl font-semibold tracking-tight">Sites</h1>
            <p class="text-sm text-muted-foreground">Choisissez un site pour consulter ses statistiques.</p>
        </div>
        <Button v-if="isAdmin && sites.length" as-child>
            <Link href="/sites/create"><Plus /> Ajouter un site</Link>
        </Button>
    </header>

    <EmptyState
        v-if="!sites.length"
        :title="isAdmin ? 'Aucun site pour le moment' : 'Aucun site attribué'"
        :description="
            isAdmin
                ? 'Ajoutez votre premier site pour commencer à mesurer son audience.'
                : 'Aucun site ne vous a été attribué pour l\'instant. Demandez l\'accès à un administrateur.'
        "
    >
        <Button v-if="isAdmin" as-child>
            <Link href="/sites/create"><Plus /> Ajouter un site</Link>
        </Button>
    </EmptyState>

    <ul v-else class="divide-y overflow-hidden rounded-xl border">
        <li v-for="site in sites" :key="site.id" class="relative">
            <Link
                :href="`/sites/${site.id}/overview`"
                class="group flex items-center gap-4 px-4 py-3.5 transition-colors hover:bg-muted/60 focus-visible:bg-muted/60 focus-visible:outline-none"
            >
                <span
                    class="flex size-9 shrink-0 items-center justify-center rounded-lg bg-primary/10 text-sm font-semibold text-primary uppercase"
                    aria-hidden="true"
                    >{{ site.name.charAt(0) }}</span
                >
                <span class="min-w-0 flex-1">
                    <span class="block truncate text-sm font-medium">{{ site.name }}</span>
                    <span class="block truncate text-sm text-muted-foreground">{{ site.domain }}</span>
                </span>
                <span class="hidden items-center gap-2 text-xs text-muted-foreground sm:flex">
                    <span
                        :class="['size-1.5 rounded-full', site.lastEventAt ? 'bg-success' : 'bg-chart-3']"
                        aria-hidden="true"
                    />
                    {{ formatLastEvent(site.lastEventAt, site.timezone) }}
                </span>
                <span v-if="site.checklist && site.checklist.done < site.checklist.total" class="w-14 shrink-0" />
                <ChevronRight
                    class="size-4 text-muted-foreground transition-transform group-hover:translate-x-0.5"
                    aria-hidden="true"
                />
            </Link>
            <Link
                v-if="site.checklist && site.checklist.done < site.checklist.total"
                :href="`/sites/${site.id}/edit`"
                class="absolute top-1/2 right-11 -translate-y-1/2 rounded-full border bg-background px-2 py-0.5 text-xs font-medium text-muted-foreground hover:text-foreground"
                :aria-label="`Configuration : ${site.checklist.done} étapes sur ${site.checklist.total}`"
                >{{ site.checklist.done }}/{{ site.checklist.total }}</Link
            >
        </li>
    </ul>
</template>
