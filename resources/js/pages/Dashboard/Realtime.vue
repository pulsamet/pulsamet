<script setup lang="ts">
import { usePoll } from '@inertiajs/vue3';
import AppCard from '../../components/AppCard.vue';
import DashboardHeader from '../../components/DashboardHeader.vue';
import StatsBoundary from '../../components/StatsBoundary.vue';
import AppLayout from '../../layouts/AppLayout.vue';
import { countryName, formatClock, formatNumber } from '../../lib/format';
import type { DashboardSite, RealtimeStats, RecentEvent, Unavailable } from '../../types/dashboard';

defineOptions({ layout: AppLayout });

const props = defineProps<{
    site: DashboardSite;
    realtime?: RealtimeStats | Unavailable;
}>();

usePoll(10_000, { only: ['realtime'] });

function maximum(stats: RealtimeStats): number {
    return Math.max(1, ...stats.pageviewsPerMinute.map((minute) => minute.pageviews));
}

function describe(event: RecentEvent): string {
    return event.kind === 'pageview' ? 'Page vue' : `Événement : ${event.name}`;
}

function details(event: RecentEvent): string {
    return [
        event.referrerDomain && `depuis ${event.referrerDomain}`,
        event.country && countryName(event.country),
        event.device,
        event.browser,
    ]
        .filter(Boolean)
        .join(' · ');
}
</script>

<template>
    <DashboardHeader :site="props.site" title="Temps réel" />

    <StatsBoundary name="realtime" :value="realtime">
        <template #default="{ data }">
            <div class="space-y-6">
                <div class="grid gap-6 md:grid-cols-3">
                    <div class="rounded-xl border border-border bg-surface p-6">
                        <p class="text-xs font-medium text-muted">Visiteurs actifs</p>
                        <p class="mt-2 text-4xl font-semibold tabular-nums" aria-live="polite">
                            {{ formatNumber(data.activeVisitors) }}
                        </p>
                        <p class="mt-1 text-xs text-muted">au cours des 5 dernières minutes</p>
                    </div>

                    <AppCard title="Pages vues par minute" class="md:col-span-2">
                        <svg
                            viewBox="0 0 300 80"
                            class="h-24 w-full"
                            role="img"
                            aria-label="Pages vues par minute sur les 30 dernières minutes"
                        >
                            <g v-for="(minute, index) in data.pageviewsPerMinute" :key="minute.minute">
                                <rect
                                    :x="index * 10 + 1"
                                    :y="80 - (minute.pageviews / maximum(data)) * 76"
                                    width="8"
                                    :height="(minute.pageviews / maximum(data)) * 76"
                                    rx="1.5"
                                    fill="#8b5cf6"
                                >
                                    <title>
                                        {{ formatClock(minute.minute, site.timezone) }} : {{ minute.pageviews }} pages
                                        vues
                                    </title>
                                </rect>
                                <rect :x="index * 10 + 1" y="78" width="8" height="2" fill="#27272a" />
                            </g>
                        </svg>
                        <p class="mt-1 text-xs text-muted">
                            30 dernières minutes, maximum : {{ formatNumber(maximum(data)) }}
                        </p>
                    </AppCard>
                </div>

                <AppCard title="Derniers événements">
                    <p v-if="!data.recentEvents.length" class="py-8 text-center text-sm text-muted">
                        Aucun événement reçu pour le moment.
                    </p>
                    <ul v-else class="divide-y divide-border text-sm">
                        <li
                            v-for="(event, index) in data.recentEvents"
                            :key="`${event.occurredAt}-${index}`"
                            class="flex flex-wrap items-baseline gap-x-4 gap-y-1 py-2"
                        >
                            <span class="w-20 shrink-0 text-xs text-muted tabular-nums">
                                {{ formatClock(event.occurredAt, site.timezone) }}
                            </span>
                            <span class="shrink-0 font-medium">{{ describe(event) }}</span>
                            <span class="min-w-0 truncate text-muted">{{ event.path }}</span>
                            <span class="ml-auto text-xs text-muted">{{ details(event) }}</span>
                        </li>
                    </ul>
                </AppCard>
            </div>
        </template>
    </StatsBoundary>
</template>
