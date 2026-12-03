<script setup lang="ts">
import { usePoll } from '@inertiajs/vue3';
import DashboardHeader from '@/components/DashboardHeader.vue';
import StatsBoundary from '@/components/StatsBoundary.vue';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';
import AppLayout from '@/layouts/AppLayout.vue';
import { countryName, formatClock, formatNumber } from '@/lib/format';
import type { DashboardSite, RealtimeStats, RecentEvent, Unavailable } from '@/types/dashboard';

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
                    <Card>
                        <CardHeader>
                            <CardTitle class="flex items-center gap-2 text-sm font-medium text-muted-foreground">
                                <span class="relative flex size-2" aria-hidden="true">
                                    <span
                                        class="absolute inline-flex size-full rounded-full bg-success opacity-60 motion-safe:animate-ping"
                                    />
                                    <span class="relative inline-flex size-2 rounded-full bg-success" />
                                </span>
                                Visiteurs actifs
                            </CardTitle>
                        </CardHeader>
                        <CardContent>
                            <p class="text-4xl font-semibold tabular-nums" aria-live="polite">
                                {{ formatNumber(data.activeVisitors) }}
                            </p>
                            <p class="mt-1 text-xs text-muted-foreground">au cours des 5 dernières minutes</p>
                        </CardContent>
                    </Card>

                    <Card class="md:col-span-2">
                        <CardHeader>
                            <CardTitle>Pages vues par minute</CardTitle>
                            <CardDescription>
                                30 dernières minutes, maximum : {{ formatNumber(maximum(data)) }}
                            </CardDescription>
                        </CardHeader>
                        <CardContent>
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
                                        fill="var(--chart-1)"
                                    >
                                        <title>
                                            {{ formatClock(minute.minute, site.timezone) }} : {{ minute.pageviews }}
                                            pages vues
                                        </title>
                                    </rect>
                                    <rect :x="index * 10 + 1" y="78" width="8" height="2" fill="var(--border)" />
                                </g>
                            </svg>
                        </CardContent>
                    </Card>
                </div>

                <Card>
                    <CardHeader>
                        <CardTitle>Derniers événements</CardTitle>
                    </CardHeader>
                    <CardContent>
                        <p v-if="!data.recentEvents.length" class="py-8 text-center text-sm text-muted-foreground">
                            Aucun événement reçu pour le moment.
                        </p>
                        <ul v-else class="divide-y divide-border text-sm">
                            <li
                                v-for="(event, index) in data.recentEvents"
                                :key="`${event.occurredAt}-${index}`"
                                class="flex flex-wrap items-baseline gap-x-4 gap-y-1 py-2"
                            >
                                <span class="w-20 shrink-0 text-xs text-muted-foreground tabular-nums">
                                    {{ formatClock(event.occurredAt, site.timezone) }}
                                </span>
                                <span class="shrink-0 font-medium">{{ describe(event) }}</span>
                                <span class="min-w-0 truncate text-muted-foreground">{{ event.path }}</span>
                                <span class="ml-auto text-xs text-muted-foreground">{{ details(event) }}</span>
                            </li>
                        </ul>
                    </CardContent>
                </Card>
            </div>
        </template>
    </StatsBoundary>
</template>
