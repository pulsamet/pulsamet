<script setup lang="ts">
import { Link, usePage } from '@inertiajs/vue3';
import DashboardHeader from '@/components/DashboardHeader.vue';
import StatsBoundary from '@/components/StatsBoundary.vue';
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/table';
import AppLayout from '@/layouts/AppLayout.vue';
import { formatNumber } from '@/lib/format';
import { urlWith } from '@/lib/url';
import type { DashboardFilters, DashboardPeriod, DashboardSite, EventsStats, Unavailable } from '@/types/dashboard';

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
                <Card>
                    <CardHeader>
                        <CardTitle>Événements personnalisés</CardTitle>
                    </CardHeader>
                    <CardContent>
                        <p v-if="!data.events.length" class="py-8 text-center text-sm text-muted-foreground">
                            Aucun événement personnalisé sur cette période.
                        </p>
                        <Table v-else>
                            <TableHeader>
                                <TableRow class="hover:bg-transparent">
                                    <TableHead>Événement</TableHead>
                                    <TableHead class="text-right">Occurrences</TableHead>
                                    <TableHead class="text-right">Visiteurs</TableHead>
                                </TableRow>
                            </TableHeader>
                            <TableBody>
                                <TableRow v-for="item in data.events" :key="item.name">
                                    <TableCell class="max-w-0 truncate">
                                        <Link
                                            :href="urlWith(page.url, { event: item.name })"
                                            preserve-scroll
                                            :class="['hover:text-primary', item.name === event ? 'text-primary' : '']"
                                        >
                                            {{ item.name }}
                                        </Link>
                                    </TableCell>
                                    <TableCell class="text-right tabular-nums">
                                        {{ formatNumber(item.occurrences) }}
                                    </TableCell>
                                    <TableCell class="text-right tabular-nums">
                                        {{ formatNumber(item.visitors) }}
                                    </TableCell>
                                </TableRow>
                            </TableBody>
                        </Table>
                    </CardContent>
                </Card>

                <Card>
                    <CardHeader>
                        <CardTitle>{{ event ? `Propriétés de « ${event} »` : 'Propriétés' }}</CardTitle>
                    </CardHeader>
                    <CardContent>
                        <p v-if="event === null" class="py-8 text-center text-sm text-muted-foreground">
                            Sélectionnez un événement pour afficher ses propriétés.
                        </p>
                        <p v-else-if="!data.properties?.length" class="py-8 text-center text-sm text-muted-foreground">
                            Aucune propriété pour cet événement sur cette période.
                        </p>
                        <Table v-else>
                            <TableHeader>
                                <TableRow class="hover:bg-transparent">
                                    <TableHead>Propriété</TableHead>
                                    <TableHead>Valeur</TableHead>
                                    <TableHead class="text-right">Occurrences</TableHead>
                                </TableRow>
                            </TableHeader>
                            <TableBody>
                                <TableRow
                                    v-for="property in data.properties"
                                    :key="`${property.key}=${property.value}`"
                                >
                                    <TableCell>{{ property.key }}</TableCell>
                                    <TableCell class="max-w-0 truncate">{{ property.value }}</TableCell>
                                    <TableCell class="text-right tabular-nums">
                                        {{ formatNumber(property.occurrences) }}
                                    </TableCell>
                                </TableRow>
                            </TableBody>
                        </Table>
                    </CardContent>
                </Card>
            </div>
        </template>
    </StatsBoundary>
</template>
