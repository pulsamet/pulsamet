<script setup lang="ts">
import { Link, usePoll } from '@inertiajs/vue3';
import { Info } from '@lucide/vue';
import { ref } from 'vue';
import BreakdownTable from '@/components/BreakdownTable.vue';
import DashboardHeader from '@/components/DashboardHeader.vue';
import LineChart from '@/components/LineChart.vue';
import StatCard from '@/components/StatCard.vue';
import StatsBoundary from '@/components/StatsBoundary.vue';
import { Alert, AlertDescription } from '@/components/ui/alert';
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import { Tabs, TabsList, TabsTrigger } from '@/components/ui/tabs';
import AppLayout from '@/layouts/AppLayout.vue';
import { changeBetween, formatDuration, formatNumber, formatPercent } from '@/lib/format';
import type {
    DashboardFilters,
    DashboardPeriod,
    DashboardSite,
    Metric,
    OverviewStats,
    Unavailable,
} from '@/types/dashboard';

defineOptions({ layout: AppLayout });

defineProps<{
    site: DashboardSite;
    period: DashboardPeriod;
    filters: DashboardFilters;
    stats?: OverviewStats | Unavailable;
}>();

usePoll(60_000, { only: ['stats'] });

const metrics: { key: Metric; label: string }[] = [
    { key: 'visitors', label: 'Visiteurs' },
    { key: 'pageviews', label: 'Pages vues' },
    { key: 'visits', label: 'Visites' },
];
const metric = ref<Metric>('visitors');

function metricLabel(key: Metric): string {
    return metrics.find((item) => item.key === key)?.label ?? '';
}
</script>

<template>
    <DashboardHeader :site="site" title="Vue d'ensemble" :period="period" :filters="filters" />

    <Alert v-if="site.lastEventAt === null" role="status">
        <Info />
        <AlertDescription>
            Aucun événement reçu pour le moment.
            <Link :href="`/sites/${site.id}/edit`" class="font-medium text-primary hover:underline">
                Consultez les instructions d'installation
            </Link>
            pour commencer la collecte.
        </AlertDescription>
    </Alert>

    <StatsBoundary name="stats" :value="stats">
        <template #default="{ data }">
            <div class="space-y-6">
                <div class="grid grid-cols-2 gap-4 lg:grid-cols-5">
                    <StatCard
                        :label="
                            data.summary.current.uniqueVisitorsIsDailySum
                                ? 'Somme des visiteurs uniques journaliers'
                                : 'Visiteurs uniques'
                        "
                        :value="formatNumber(data.summary.current.uniqueVisitors)"
                        :change="
                            changeBetween(data.summary.current.uniqueVisitors, data.summary.previous.uniqueVisitors)
                        "
                    />
                    <StatCard
                        label="Visites"
                        :value="formatNumber(data.summary.current.visits)"
                        :change="changeBetween(data.summary.current.visits, data.summary.previous.visits)"
                    />
                    <StatCard
                        label="Pages vues"
                        :value="formatNumber(data.summary.current.pageviews)"
                        :change="changeBetween(data.summary.current.pageviews, data.summary.previous.pageviews)"
                    />
                    <StatCard
                        label="Taux de rebond"
                        :value="formatPercent(data.summary.current.bounceRate)"
                        :change="changeBetween(data.summary.current.bounceRate, data.summary.previous.bounceRate)"
                        lower-is-better
                    />
                    <StatCard
                        label="Durée moyenne estimée"
                        :value="formatDuration(data.summary.current.avgVisitDurationSeconds)"
                        :change="
                            changeBetween(
                                data.summary.current.avgVisitDurationSeconds,
                                data.summary.previous.avgVisitDurationSeconds,
                            )
                        "
                    />
                </div>

                <Card>
                    <CardHeader class="flex flex-wrap items-center justify-between gap-2">
                        <CardTitle>Fréquentation</CardTitle>
                        <Tabs v-model="metric">
                            <TabsList aria-label="Indicateur affiché">
                                <TabsTrigger v-for="item in metrics" :key="item.key" :value="item.key">
                                    {{ item.label }}
                                </TabsTrigger>
                            </TabsList>
                        </Tabs>
                    </CardHeader>
                    <CardContent>
                        <LineChart
                            :current="data.timeseries.current"
                            :previous="data.timeseries.previous"
                            :metric="metric"
                            :metric-label="metricLabel(metric)"
                            :interval="period.interval"
                        />
                    </CardContent>
                </Card>

                <div class="grid gap-6 md:grid-cols-2">
                    <BreakdownTable
                        title="Pages populaires"
                        label="Page"
                        :rows="data.pages"
                        format="page"
                        filter-key="page"
                        :columns="['visitors', 'pageviews']"
                    />
                    <BreakdownTable
                        title="Sources"
                        label="Source"
                        :rows="data.sources"
                        format="source"
                        filter-key="source"
                    />
                    <BreakdownTable
                        title="Pays"
                        label="Pays"
                        :rows="data.countries"
                        format="country"
                        filter-key="country"
                    />
                    <BreakdownTable title="Appareils" label="Appareil" :rows="data.devices" filter-key="device" />
                </div>
            </div>
        </template>
    </StatsBoundary>
</template>
