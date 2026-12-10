<script setup lang="ts">
import { Link, usePoll } from '@inertiajs/vue3';
import { CircleHelp, Info, TriangleAlert } from '@lucide/vue';
import { computed, ref } from 'vue';
import BreakdownTable from '@/components/BreakdownTable.vue';
import DashboardHeader from '@/components/DashboardHeader.vue';
import GeoipAttribution from '@/components/GeoipAttribution.vue';
import LineChart from '@/components/LineChart.vue';
import StatCard from '@/components/StatCard.vue';
import StatsBoundary from '@/components/StatsBoundary.vue';
import { Alert, AlertDescription } from '@/components/ui/alert';
import { Tooltip, TooltipContent, TooltipProvider, TooltipTrigger } from '@/components/ui/tooltip';
import AppLayout from '@/layouts/AppLayout.vue';
import { changeBetween, formatDate, formatDuration, formatNumber, formatPercent } from '@/lib/format';
import type {
    DashboardFilters,
    DashboardPeriod,
    DashboardSite,
    DownMonitor,
    Maintenance,
    Metric,
    OverviewStats,
    Outage,
    Unavailable,
} from '@/types/dashboard';

defineOptions({ layout: AppLayout });

const props = defineProps<{
    site: DashboardSite;
    period: DashboardPeriod;
    filters: DashboardFilters;
    downMonitors: DownMonitor[];
    outages: Outage[];
    maintenance: Maintenance[];
    stats?: OverviewStats | Unavailable;
}>();

usePoll(60_000, { only: ['stats'] });

const outageSummary = computed(() => {
    const [first] = props.downMonitors;

    if (first === undefined) {
        return null;
    }

    if (props.downMonitors.length > 1) {
        return { text: `${props.downMonitors.length} moniteurs en panne`, href: '/monitors' };
    }

    const since = first.since === null ? null : Math.max(0, (Date.now() - Date.parse(first.since)) / 1000);

    return {
        text: `${first.name} est en panne${since === null ? '' : ` depuis ${formatDuration(since)}`}`,
        href: `/monitors/${first.id}`,
    };
});

const metrics: { key: Metric; label: string }[] = [
    { key: 'visitors', label: 'Visiteurs' },
    { key: 'pageviews', label: 'Pages vues' },
    { key: 'visits', label: 'Sessions' },
];
const metric = ref<Metric>('visitors');

function metricLabel(key: Metric): string {
    return metrics.find((item) => item.key === key)?.label ?? '';
}
</script>

<template>
    <DashboardHeader :site="site" title="Vue d'ensemble" :period="period" :filters="filters" />

    <Alert v-if="outageSummary" role="status" class="border-destructive/40">
        <TriangleAlert />
        <AlertDescription>
            {{ outageSummary.text }}.
            <Link :href="outageSummary.href" class="font-medium text-primary hover:underline">Voir le détail</Link>
        </AlertDescription>
    </Alert>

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
                <section class="overflow-hidden rounded-xl border bg-card" aria-label="Fréquentation">
                    <div class="grid grid-cols-2 gap-px border-b bg-border lg:grid-cols-5">
                        <StatCard
                            class="col-span-2 lg:col-span-1"
                            :label="
                                data.summary.current.uniqueVisitorsIsDailySum
                                    ? 'Visiteurs (somme journalière)'
                                    : 'Visiteurs uniques'
                            "
                            :value="formatNumber(data.summary.current.uniqueVisitors)"
                            :change="
                                changeBetween(data.summary.current.uniqueVisitors, data.summary.previous.uniqueVisitors)
                            "
                            selectable
                            :selected="metric === 'visitors'"
                            @select="metric = 'visitors'"
                        />
                        <StatCard
                            label="Sessions"
                            :value="formatNumber(data.summary.current.visits)"
                            :change="changeBetween(data.summary.current.visits, data.summary.previous.visits)"
                            selectable
                            :selected="metric === 'visits'"
                            @select="metric = 'visits'"
                        />
                        <StatCard
                            label="Pages vues"
                            :value="formatNumber(data.summary.current.pageviews)"
                            :change="changeBetween(data.summary.current.pageviews, data.summary.previous.pageviews)"
                            selectable
                            :selected="metric === 'pageviews'"
                            @select="metric = 'pageviews'"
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

                    <div class="px-3 pt-5 pb-3 sm:px-5">
                        <div
                            v-if="data.cloudflare?.coverage"
                            class="flex items-center gap-1.5 px-2 pb-2 text-xs text-muted-foreground"
                        >
                            <span class="tabular-nums">
                                Couverture du script : {{ formatPercent(data.cloudflare.coverage.ratio * 100) }}
                                <template v-if="data.cloudflare.coverage.since">
                                    (depuis le
                                    {{ formatDate(data.cloudflare.coverage.since, { dateStyle: 'medium' }) }})
                                </template>
                            </span>
                            <TooltipProvider>
                                <Tooltip>
                                    <TooltipTrigger as-child>
                                        <button
                                            type="button"
                                            aria-label="Aide sur la couverture du script"
                                            class="rounded-full hover:text-foreground focus-visible:ring-3 focus-visible:ring-ring/40 focus-visible:outline-none"
                                        >
                                            <CircleHelp class="size-3.5" aria-hidden="true" />
                                        </button>
                                    </TooltipTrigger>
                                    <TooltipContent side="bottom" class="block max-w-sm text-left">
                                        Part des visites comptées par Cloudflare que le script Pulsamet a aussi vues.
                                        L'écart vient des bloqueurs de publicité, du JavaScript désactivé et des robots
                                        que Cloudflare ne reconnaît pas. Une chute soudaine peut signaler un script
                                        retiré ou bloqué.
                                    </TooltipContent>
                                </Tooltip>
                            </TooltipProvider>
                        </div>
                        <LineChart
                            :current="data.timeseries.current"
                            :previous="data.timeseries.previous"
                            :metric="metric"
                            :metric-label="metricLabel(metric)"
                            :interval="period.interval"
                            :outages="outages"
                            :maintenance="maintenance"
                            :errors="data.cloudflare?.errors"
                        />
                    </div>
                </section>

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

                <GeoipAttribution />
            </div>
        </template>
    </StatsBoundary>
</template>
