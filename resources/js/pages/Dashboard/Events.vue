<script setup lang="ts">
import { Link, usePage } from '@inertiajs/vue3';
import { computed } from 'vue';
import DashboardHeader from '@/components/DashboardHeader.vue';
import EventPropertyCard from '@/components/EventPropertyCard.vue';
import PageAddress from '@/components/PageAddress.vue';
import StatsBoundary from '@/components/StatsBoundary.vue';
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/table';
import AppLayout from '@/layouts/AppLayout.vue';
import { displayValue, summarizeProperties } from '@/lib/event-properties';
import { formatDateTime, formatNumber } from '@/lib/format';
import { pageAddress, urlWith } from '@/lib/url';
import type { DashboardFilters, DashboardPeriod, DashboardSite, EventsStats, Unavailable } from '@/types/dashboard';

defineOptions({ layout: AppLayout });

const props = defineProps<{
    site: DashboardSite;
    period: DashboardPeriod;
    filters: DashboardFilters;
    event: string | null;
    stats?: EventsStats | Unavailable;
}>();

const page = usePage();

const properties = computed(() =>
    props.stats && 'events' in props.stats ? summarizeProperties(props.stats.properties ?? []) : [],
);

function propertyValue(occurrenceProps: { key: string; value: string }[], key: string): string | null {
    const value = occurrenceProps.find((prop) => prop.key === key)?.value;

    return value === undefined ? null : displayValue(value);
}
</script>

<template>
    <DashboardHeader :site="site" title="Événements" :period="period" :filters="filters" />

    <StatsBoundary name="stats" :value="stats">
        <template #default="{ data }">
            <div class="grid gap-6 xl:grid-cols-[minmax(0,20rem)_minmax(0,1fr)]">
                <Card>
                    <CardHeader>
                        <CardTitle>Événements personnalisés</CardTitle>
                    </CardHeader>
                    <CardContent>
                        <p v-if="!data.events.length" class="py-8 text-center text-sm text-muted-foreground">
                            Aucun événement personnalisé sur cette période.
                        </p>
                        <div
                            v-else
                            class="max-h-100 overflow-auto overscroll-contain [&>[data-slot=table-container]]:overflow-visible"
                        >
                            <Table>
                                <TableHeader class="sticky top-0 z-10 bg-card">
                                    <TableRow class="hover:bg-transparent">
                                        <TableHead>Événement</TableHead>
                                        <TableHead class="text-right">Occurrences</TableHead>
                                        <TableHead class="text-right">Visiteurs</TableHead>
                                    </TableRow>
                                </TableHeader>
                                <TableBody>
                                    <TableRow
                                        v-for="item in data.events"
                                        :key="item.name"
                                        :class="item.name === event ? 'bg-primary/5' : ''"
                                    >
                                        <TableCell class="max-w-0 truncate">
                                            <Link
                                                :href="urlWith(page.url, { event: item.name })"
                                                preserve-scroll
                                                :aria-current="item.name === event ? 'true' : undefined"
                                                :class="[
                                                    'hover:text-primary',
                                                    item.name === event ? 'font-medium text-primary' : '',
                                                ]"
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
                        </div>
                    </CardContent>
                </Card>

                <div class="flex min-w-0 flex-col gap-6 [&>:last-child]:flex-1">
                    <p
                        v-if="event === null"
                        class="flex items-center justify-center rounded-xl border border-dashed px-6 py-16 text-center text-sm text-muted-foreground"
                    >
                        Sélectionnez un événement pour afficher ses propriétés et ses dernières occurrences.
                    </p>

                    <template v-else>
                        <section class="space-y-3">
                            <h2 class="text-base font-semibold">
                                Propriétés de <span class="font-mono">{{ event }}</span>
                            </h2>
                            <p
                                v-if="!properties.length"
                                class="rounded-xl border border-dashed px-6 py-10 text-center text-sm text-muted-foreground"
                            >
                                Aucune propriété pour cet événement sur cette période.
                            </p>
                            <div v-else class="grid gap-4 sm:grid-cols-2">
                                <EventPropertyCard
                                    v-for="property in properties"
                                    :key="property.key"
                                    :property="property"
                                />
                            </div>
                        </section>

                        <Card>
                            <CardHeader>
                                <CardTitle>Dernières occurrences</CardTitle>
                            </CardHeader>
                            <CardContent>
                                <p
                                    v-if="!data.occurrences?.length"
                                    class="py-8 text-center text-sm text-muted-foreground"
                                >
                                    Aucune occurrence sur cette période.
                                </p>
                                <div
                                    v-else
                                    class="max-h-100 overflow-auto overscroll-contain [&>[data-slot=table-container]]:overflow-visible"
                                >
                                    <Table>
                                        <TableHeader class="sticky top-0 z-10 bg-card">
                                            <TableRow class="hover:bg-transparent">
                                                <TableHead class="whitespace-nowrap">Date</TableHead>
                                                <TableHead>Page</TableHead>
                                                <TableHead
                                                    v-for="property in properties"
                                                    :key="property.key"
                                                    class="font-mono whitespace-nowrap"
                                                >
                                                    {{ property.key }}
                                                </TableHead>
                                                <TableHead class="text-right">Session</TableHead>
                                            </TableRow>
                                        </TableHeader>
                                        <TableBody>
                                            <TableRow
                                                v-for="(occurrence, index) in data.occurrences"
                                                :key="`${occurrence.occurredAt}-${index}`"
                                            >
                                                <TableCell class="whitespace-nowrap tabular-nums">
                                                    {{ formatDateTime(occurrence.occurredAt, site.timezone) }}
                                                </TableCell>
                                                <TableCell
                                                    class="max-w-48 truncate"
                                                    :title="pageAddress(occurrence.path, occurrence.query)"
                                                >
                                                    <PageAddress :path="occurrence.path" :query="occurrence.query" />
                                                </TableCell>
                                                <TableCell
                                                    v-for="property in properties"
                                                    :key="property.key"
                                                    class="max-w-56 truncate"
                                                >
                                                    <span v-if="propertyValue(occurrence.props, property.key) !== null">
                                                        {{ propertyValue(occurrence.props, property.key) }}
                                                    </span>
                                                    <span v-else class="text-muted-foreground">-</span>
                                                </TableCell>
                                                <TableCell class="text-right">
                                                    <Link
                                                        :href="`/sites/${site.id}/sessions/${occurrence.visitId}`"
                                                        class="text-primary hover:underline"
                                                    >
                                                        Voir
                                                    </Link>
                                                </TableCell>
                                            </TableRow>
                                        </TableBody>
                                    </Table>
                                </div>
                            </CardContent>
                        </Card>
                    </template>
                </div>
            </div>
        </template>
    </StatsBoundary>
</template>
