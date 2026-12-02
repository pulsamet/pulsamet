<script setup lang="ts">
import { Link, usePage } from '@inertiajs/vue3';
import AppCard from '../../components/AppCard.vue';
import DashboardHeader from '../../components/DashboardHeader.vue';
import StatsBoundary from '../../components/StatsBoundary.vue';
import AppLayout from '../../layouts/AppLayout.vue';
import { formatNumber } from '../../lib/format';
import { urlWith } from '../../lib/url';
import type { DashboardFilters, DashboardPeriod, DashboardSite, EventsStats, Unavailable } from '../../types/dashboard';

defineOptions({ layout: AppLayout });

defineProps<{
    site: DashboardSite;
    period: DashboardPeriod;
    filters: DashboardFilters;
    event: string | null;
    stats?: EventsStats | Unavailable;
}>();

const page = usePage();
</script>

<template>
    <DashboardHeader :site="site" title="Événements" :period="period" :filters="filters" />

    <StatsBoundary name="stats" :value="stats">
        <template #default="{ data }">
            <div class="grid gap-6 lg:grid-cols-2">
                <AppCard title="Événements personnalisés">
                    <p v-if="!data.events.length" class="py-8 text-center text-sm text-muted">
                        Aucun événement personnalisé sur cette période.
                    </p>
                    <table v-else class="w-full text-sm">
                        <thead>
                            <tr class="text-left text-xs text-muted">
                                <th scope="col" class="pb-2 font-medium">Événement</th>
                                <th scope="col" class="pb-2 pl-3 text-right font-medium">Occurrences</th>
                                <th scope="col" class="pb-2 pl-3 text-right font-medium">Visiteurs</th>
                            </tr>
                        </thead>
                        <tbody>
                            <tr v-for="item in data.events" :key="item.name">
                                <td class="max-w-0 truncate py-1.5">
                                    <Link
                                        :href="urlWith(page.url, { event: item.name })"
                                        preserve-scroll
                                        :class="['hover:text-accent', item.name === event ? 'text-accent' : '']"
                                    >
                                        {{ item.name }}
                                    </Link>
                                </td>
                                <td class="py-1.5 pl-3 text-right tabular-nums">
                                    {{ formatNumber(item.occurrences) }}
                                </td>
                                <td class="py-1.5 pl-3 text-right tabular-nums">{{ formatNumber(item.visitors) }}</td>
                            </tr>
                        </tbody>
                    </table>
                </AppCard>

                <AppCard :title="event ? `Propriétés de « ${event} »` : 'Propriétés'">
                    <p v-if="event === null" class="py-8 text-center text-sm text-muted">
                        Sélectionnez un événement pour afficher ses propriétés.
                    </p>
                    <p v-else-if="!data.properties?.length" class="py-8 text-center text-sm text-muted">
                        Aucune propriété pour cet événement sur cette période.
                    </p>
                    <table v-else class="w-full text-sm">
                        <thead>
                            <tr class="text-left text-xs text-muted">
                                <th scope="col" class="pb-2 font-medium">Propriété</th>
                                <th scope="col" class="pb-2 pl-3 font-medium">Valeur</th>
                                <th scope="col" class="pb-2 pl-3 text-right font-medium">Occurrences</th>
                            </tr>
                        </thead>
                        <tbody>
                            <tr v-for="property in data.properties" :key="`${property.key}=${property.value}`">
                                <td class="py-1.5">{{ property.key }}</td>
                                <td class="max-w-0 truncate py-1.5 pl-3">{{ property.value }}</td>
                                <td class="py-1.5 pl-3 text-right tabular-nums">
                                    {{ formatNumber(property.occurrences) }}
                                </td>
                            </tr>
                        </tbody>
                    </table>
                </AppCard>
            </div>
        </template>
    </StatsBoundary>
</template>
