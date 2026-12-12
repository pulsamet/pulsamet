<script setup lang="ts">
import { Head, Link, usePoll } from '@inertiajs/vue3';
import { ArrowRight, Eye, Users, Zap } from '@lucide/vue';
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue';
import DashboardHeader from '@/components/DashboardHeader.vue';
import PageAddress from '@/components/PageAddress.vue';
import RealtimeChart from '@/components/RealtimeChart.vue';
import StatsBoundary from '@/components/StatsBoundary.vue';
import { Badge } from '@/components/ui/badge';
import { Card, CardContent } from '@/components/ui/card';
import AppLayout from '@/layouts/AppLayout.vue';
import { countryName, deviceName, formatClock, formatDateTime, formatDuration, formatNumber } from '@/lib/format';
import { pageAddress } from '@/lib/url';
import type { DashboardSite, RealtimeEvent, RealtimeRank, RealtimeStats, Unavailable } from '@/types/dashboard';

defineOptions({ layout: AppLayout });

const props = defineProps<{
    site: DashboardSite;
    realtime?: RealtimeStats | Unavailable;
}>();

usePoll(5_000, { only: ['realtime'] });

const now = ref(Date.now());
let timer: ReturnType<typeof setInterval> | undefined;

onMounted(() => {
    timer = setInterval(() => (now.value = Date.now()), 1_000);
});

onBeforeUnmount(() => clearInterval(timer));

const loaded = computed(() => (props.realtime && !('unavailable' in props.realtime) ? props.realtime : null));

const title = computed(() =>
    loaded.value
        ? `(${loaded.value.activeVisitors}) Temps réel · ${props.site.name}`
        : `Temps réel · ${props.site.name}`,
);

const secondsSinceUpdate = computed(() =>
    loaded.value ? Math.max(0, Math.floor((now.value - loaded.value.updatedAt) / 1000)) : 0,
);

const RANKED_ROWS = 5;

const onlyCustom = ref(false);

function eventKey(event: RealtimeEvent): string {
    return `${event.occurredAt}-${event.visitId}-${event.name}-${event.path}-${event.query}`;
}

const seenKeys = new Set<string>();
const freshKeys = ref(new Set<string>());
let firstLoad = true;

watch(
    () => loaded.value?.recentEvents,
    (events) => {
        if (!events) {
            return;
        }

        const keys = events.map(eventKey);
        freshKeys.value = firstLoad ? new Set() : new Set(keys.filter((key) => !seenKeys.has(key)));
        keys.forEach((key) => seenKeys.add(key));
        firstLoad = false;
    },
    { immediate: true },
);

function eventTime(occurredAt: number): string {
    const day = (timestamp: number) =>
        new Date(timestamp).toLocaleDateString('fr-FR', { timeZone: props.site.timezone });

    return day(occurredAt) === day(now.value)
        ? formatClock(occurredAt, props.site.timezone)
        : formatDateTime(occurredAt, props.site.timezone);
}

function visibleEvents(events: RealtimeEvent[]): RealtimeEvent[] {
    return onlyCustom.value ? events.filter((event) => event.kind === 'custom') : events;
}

function flag(country: string): string {
    if (!/^[A-Z]{2}$/i.test(country) || country.toUpperCase() === 'ZZ') return '🌐';

    return String.fromCodePoint(...[...country.toUpperCase()].map((letter) => 0x1f1a5 + letter.charCodeAt(0)));
}

function sourceName(source: string): string {
    return source === '' ? 'Direct' : source;
}

function width(rank: RealtimeRank, ranks: RealtimeRank[]): string {
    return `${(rank.visitors / Math.max(1, ...ranks.map((row) => row.visitors))) * 100}%`;
}

function origin(event: RealtimeEvent): string {
    return [event.referrerDomain && `depuis ${event.referrerDomain}`, event.country && countryName(event.country)]
        .filter(Boolean)
        .join(' · ');
}

const rankings = computed(() =>
    loaded.value
        ? [
              {
                  id: 'active-pages',
                  title: 'Pages actives',
                  rows: loaded.value.topPages.map((rank) => ({ rank, label: rank.value, flag: null })),
              },
              {
                  id: 'active-sources',
                  title: 'Sources',
                  rows: loaded.value.topSources.map((rank) => ({ rank, label: sourceName(rank.value), flag: null })),
              },
              {
                  id: 'active-countries',
                  title: 'Pays',
                  rows: loaded.value.topCountries.map((rank) => ({
                      rank,
                      label: countryName(rank.value),
                      flag: flag(rank.value),
                  })),
              },
          ]
        : [],
);
</script>

<template>
    <Head :title="title" />

    <DashboardHeader :site="props.site" title="Temps réel" />

    <StatsBoundary name="realtime" :value="realtime">
        <template #default="{ data }">
            <div class="space-y-6">
                <Card>
                    <CardContent class="grid gap-6 md:grid-cols-[11rem_minmax(0,1fr)] md:items-center">
                        <div>
                            <p class="flex items-center gap-2 text-sm font-medium text-muted-foreground">
                                <span class="relative flex size-2" aria-hidden="true">
                                    <span
                                        class="absolute inline-flex size-full rounded-full bg-success opacity-60 motion-safe:animate-ping"
                                    />
                                    <span class="relative inline-flex size-2 rounded-full bg-success" />
                                </span>
                                Visiteurs actifs
                            </p>
                            <p class="mt-2 text-5xl font-semibold tabular-nums" aria-live="polite">
                                {{ formatNumber(data.activeVisitors) }}
                            </p>
                            <p class="mt-1 text-xs text-muted-foreground">sur les 5 dernières minutes</p>
                            <p class="mt-3 text-xs text-muted-foreground tabular-nums">
                                Mis à jour il y a {{ secondsSinceUpdate }} s
                            </p>
                        </div>
                        <div class="min-w-0">
                            <h2 class="mb-2 text-sm font-semibold">Activité des 30 dernières minutes</h2>
                            <RealtimeChart :minutes="data.perMinute" :timezone="site.timezone" />
                        </div>
                    </CardContent>
                </Card>

                <div class="grid gap-6 md:grid-cols-3">
                    <section
                        v-for="ranking in rankings"
                        :key="ranking.id"
                        class="rounded-xl border bg-card px-3 py-4"
                        :aria-labelledby="ranking.id"
                    >
                        <h2 :id="ranking.id" class="px-2 pb-2 text-sm font-semibold">{{ ranking.title }}</h2>
                        <p v-if="!ranking.rows.length" class="px-2 py-4 text-sm text-muted-foreground">
                            Aucune donnée pour le moment.
                        </p>
                        <ol v-else class="space-y-0.5 text-sm">
                            <li
                                v-for="row in ranking.rows.slice(0, RANKED_ROWS)"
                                :key="row.rank.value"
                                class="group flex items-center gap-3"
                            >
                                <div class="relative flex h-8 min-w-0 flex-1 items-center rounded-md">
                                    <span
                                        class="absolute inset-y-0 left-0 rounded-md bg-primary/10 transition-colors group-hover:bg-primary/15"
                                        :style="{
                                            width: width(
                                                row.rank,
                                                ranking.rows.map((item) => item.rank),
                                            ),
                                        }"
                                        aria-hidden="true"
                                    />
                                    <span class="relative flex min-w-0 items-center gap-2 px-2" :title="row.label">
                                        <span v-if="row.flag" class="text-sm leading-none" aria-hidden="true">{{
                                            row.flag
                                        }}</span>
                                        <span class="truncate">{{ row.label }}</span>
                                    </span>
                                </div>
                                <span class="w-6 shrink-0 pr-2 text-right font-medium tabular-nums">
                                    {{ row.rank.visitors }}
                                </span>
                            </li>
                        </ol>
                    </section>
                </div>

                <div class="grid gap-6 xl:grid-cols-2">
                    <section class="flex min-w-0 flex-col rounded-xl border bg-card" aria-labelledby="who-title">
                        <h2 id="who-title" class="flex min-h-14 items-center gap-2 px-5 py-2 text-sm font-semibold">
                            <Users class="size-4 text-muted-foreground" aria-hidden="true" />
                            Qui est là maintenant
                        </h2>

                        <p
                            v-if="!data.visitors.length"
                            class="grid h-100 place-items-center border-t px-5 text-center text-sm text-muted-foreground"
                        >
                            Personne sur le site en ce moment.
                        </p>
                        <ul
                            v-else
                            class="relative h-100 divide-y divide-border overflow-y-auto overscroll-contain border-t"
                        >
                            <li v-for="visit in data.visitors" :key="visit.id">
                                <Link
                                    :href="`/sites/${site.id}/sessions/${visit.id}`"
                                    class="group flex items-center gap-3 px-5 py-3 text-sm transition-colors outline-none hover:bg-muted/50 focus-visible:bg-muted/50"
                                >
                                    <span
                                        class="text-xl leading-none"
                                        :title="countryName(visit.country)"
                                        aria-hidden="true"
                                    >
                                        {{ flag(visit.country) }}
                                    </span>
                                    <div class="min-w-0 flex-1">
                                        <p
                                            class="truncate font-medium"
                                            :title="pageAddress(visit.currentPage, visit.currentQuery)"
                                        >
                                            <span class="sr-only">{{ countryName(visit.country) }}, </span
                                            ><PageAddress :path="visit.currentPage" :query="visit.currentQuery" />
                                        </p>
                                        <p class="truncate text-xs text-muted-foreground">
                                            <template v-if="visit.entryPage !== visit.currentPage"
                                                >Arrivé par {{ visit.entryPage }} ·
                                            </template>
                                            {{ sourceName(visit.source) }} · {{ deviceName(visit.device) }}
                                            <template v-if="visit.browser"> · {{ visit.browser }}</template>
                                        </p>
                                    </div>
                                    <div class="shrink-0 text-right text-xs text-muted-foreground tabular-nums">
                                        <p class="font-medium text-foreground">
                                            {{ formatDuration(Math.max(0, (now - visit.startedAt) / 1000)) }}
                                        </p>
                                        <p>{{ visit.pageviews }} {{ visit.pageviews > 1 ? 'pages' : 'page' }}</p>
                                    </div>
                                    <ArrowRight
                                        class="size-4 shrink-0 text-muted-foreground transition-transform group-hover:translate-x-0.5"
                                        aria-hidden="true"
                                    />
                                </Link>
                            </li>
                        </ul>
                    </section>

                    <section class="flex min-w-0 flex-col rounded-xl border bg-card" aria-labelledby="feed-title">
                        <div class="flex min-h-14 flex-wrap items-center justify-between gap-3 px-5 py-2">
                            <h2 id="feed-title" class="text-sm font-semibold">Derniers événements</h2>
                            <div class="flex gap-1" role="group" aria-label="Filtrer les événements">
                                <button
                                    v-for="option in [
                                        { label: 'Tous', custom: false },
                                        { label: 'Événements personnalisés', custom: true },
                                    ]"
                                    :key="option.label"
                                    type="button"
                                    :aria-pressed="onlyCustom === option.custom"
                                    :class="[
                                        'rounded-md px-2.5 py-1 text-xs font-medium transition-colors focus-visible:ring-3 focus-visible:ring-ring/50 focus-visible:outline-none',
                                        onlyCustom === option.custom
                                            ? 'bg-primary/15 text-primary'
                                            : 'text-muted-foreground hover:bg-muted',
                                    ]"
                                    @click="onlyCustom = option.custom"
                                >
                                    {{ option.label }}
                                </button>
                            </div>
                        </div>

                        <p
                            v-if="!visibleEvents(data.recentEvents).length"
                            class="px-5 py-10 text-center text-sm text-muted-foreground"
                        >
                            Aucun événement reçu pour le moment.
                        </p>
                        <ul
                            v-else
                            class="relative h-100 divide-y divide-border overflow-y-auto overscroll-contain border-t text-sm"
                        >
                            <li
                                v-for="event in visibleEvents(data.recentEvents)"
                                :key="eventKey(event)"
                                :class="freshKeys.has(eventKey(event)) && 'realtime-fresh'"
                            >
                                <Link
                                    :href="`/sites/${site.id}/sessions/${event.visitId}`"
                                    class="flex items-center gap-3 px-5 py-2.5 transition-colors outline-none hover:bg-muted/50 focus-visible:bg-muted/50"
                                >
                                    <span
                                        class="min-w-16 shrink-0 text-xs whitespace-nowrap text-muted-foreground tabular-nums"
                                    >
                                        {{ eventTime(event.occurredAt) }}
                                    </span>
                                    <component
                                        :is="event.kind === 'custom' ? Zap : Eye"
                                        class="size-4 shrink-0 text-muted-foreground"
                                        aria-hidden="true"
                                    />
                                    <span class="shrink-0 text-base leading-none" aria-hidden="true">{{
                                        flag(event.country)
                                    }}</span>
                                    <span class="min-w-0 truncate">
                                        <span v-if="event.kind === 'custom'" class="font-medium">{{ event.name }}</span>
                                        <span v-else class="sr-only">Page vue </span>
                                        <span
                                            :class="event.kind === 'custom' ? 'text-muted-foreground' : 'font-medium'"
                                        >
                                            {{ event.kind === 'custom' ? ' ' : ''
                                            }}<PageAddress :path="event.path" :query="event.query" />
                                        </span>
                                    </span>
                                    <Badge v-if="event.fromServer" variant="secondary">serveur</Badge>
                                    <span
                                        class="ml-auto hidden max-w-[40%] truncate text-xs text-muted-foreground sm:block"
                                    >
                                        {{ origin(event) }}
                                    </span>
                                </Link>
                            </li>
                        </ul>
                    </section>
                </div>
            </div>
        </template>
    </StatsBoundary>
</template>

<style scoped>
.realtime-fresh {
    animation: realtime-fresh 2s ease-out;
}

@keyframes realtime-fresh {
    from {
        background-color: color-mix(in oklab, var(--primary) 15%, transparent);
    }
    to {
        background-color: transparent;
    }
}

@media (prefers-reduced-motion: reduce) {
    .realtime-fresh {
        animation: none;
    }
}
</style>
