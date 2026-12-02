<script setup lang="ts">
import { Link, usePoll } from '@inertiajs/vue3';
import { ref } from 'vue';
import AppCard from '../../components/AppCard.vue';
import BreakdownTable from '../../components/BreakdownTable.vue';
import DashboardHeader from '../../components/DashboardHeader.vue';
import LineChart from '../../components/LineChart.vue';
import StatCard from '../../components/StatCard.vue';
import StatsBoundary from '../../components/StatsBoundary.vue';
import AppLayout from '../../layouts/AppLayout.vue';
import { changeBetween, formatDuration, formatNumber, formatPercent } from '../../lib/format';
import type {
    DashboardFilters,
    DashboardPeriod,
    DashboardSite,
    Metric,
    OverviewStats,
    Unavailable,
} from '../../types/dashboard';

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

    <div
        v-if="site.lastEventAt === null"
        class="mb-6 rounded-lg border border-accent/40 bg-accent/10 px-4 py-3 text-sm"
        role="status"
    >
        Aucun événement reçu pour le moment.
        <Link :href="`/sites/${site.id}/edit`" class="font-medium text-accent hover:underline">
            Consultez les instructions d'installation
        </Link>
        pour commencer la collecte.
    </div>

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

                <AppCard>
                    <div class="mb-4 flex flex-wrap items-center justify-between gap-2">
                        <h2 class="text-base font-semibold">Fréquentation</h2>
                        <div class="flex gap-1" role="tablist" aria-label="Indicateur affiché">
                            <button
                                v-for="item in metrics"
                                :key="item.key"
                                type="button"
                                role="tab"
                                :aria-selected="metric === item.key"
                                :class="[
                                    'rounded-lg px-3 py-1 text-xs transition',
                                    metric === item.key
                                        ? 'bg-accent/15 text-foreground'
                                        : 'text-muted hover:text-foreground',
                                ]"
                                @click="metric = item.key"
                            >
                                {{ item.label }}
                            </button>
                        </div>
                    </div>
                    <LineChart
                        :current="data.timeseries.current"
                        :previous="data.timeseries.previous"
                        :metric="metric"
                        :metric-label="metricLabel(metric)"
                        :interval="period.interval"
                    />
                </AppCard>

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
