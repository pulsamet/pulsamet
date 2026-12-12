<script setup lang="ts">
import { Link } from '@inertiajs/vue3';
import {
    AppWindow,
    ArrowLeft,
    Compass,
    FileText,
    Megaphone,
    Monitor,
    Share2,
    Smartphone,
    Tablet,
    Zap,
} from '@lucide/vue';
import { computed, type Component } from 'vue';
import KeyValueList from '@/components/KeyValueList.vue';
import PageAddress from '@/components/PageAddress.vue';
import StatCard from '@/components/StatCard.vue';
import UnavailableNotice from '@/components/UnavailableNotice.vue';
import AppLayout from '@/layouts/AppLayout.vue';
import { countryName, deviceName, formatClock, formatDate, formatDuration, formatNumber } from '@/lib/format';
import { queryEntries } from '@/lib/url';
import type { DashboardSite, Journey, JourneyEvent, Unavailable } from '@/types/dashboard';

defineOptions({ layout: AppLayout });

const props = defineProps<{
    site: DashboardSite;
    journey: Journey | Unavailable;
}>();

const PAUSE_SECONDS = 5 * 60;

// Un site qui complète son adresse au chargement (filtre par défaut...) envoie plusieurs vues d'affilée.
const SAME_PAGE_SECONDS = 2;

interface TimelineStep {
    event: JourneyEvent;
    views: number;
    isEntry: boolean;
    isExit: boolean;
    secondsOnPage: number | null;
    pauseBeforeSeconds: number | null;
}

const loaded = computed(() => ('unavailable' in props.journey ? null : props.journey));

const groupedEvents = computed(() => {
    const groups: { event: JourneyEvent; lastSeenAt: number; views: number }[] = [];

    for (const event of loaded.value?.events ?? []) {
        const group = groups.at(-1);
        const continuesPage =
            group?.event.kind === 'pageview' &&
            event.kind === 'pageview' &&
            group.event.path === event.path &&
            event.occurredAt - group.lastSeenAt <= SAME_PAGE_SECONDS * 1000;

        if (group && continuesPage) {
            group.event = { ...group.event, query: event.query };
            group.lastSeenAt = event.occurredAt;
            group.views += 1;
        } else {
            groups.push({ event, lastSeenAt: event.occurredAt, views: 1 });
        }
    }

    return groups;
});

const steps = computed<TimelineStep[]>(() => {
    const events = groupedEvents.value.map((group) => group.event);
    const pageviewIndexes = events.flatMap((event, index) => (event.kind === 'pageview' ? [index] : []));
    const firstPageview = pageviewIndexes[0];
    const lastPageview = pageviewIndexes.at(-1);

    return groupedEvents.value.map(({ event, views }, index) => {
        const nextPageview = pageviewIndexes.find((candidate) => candidate > index);
        const previous = events[index - 1];
        const gap = previous ? (event.occurredAt - previous.occurredAt) / 1000 : 0;

        return {
            event,
            views,
            isEntry: index === firstPageview,
            isExit: index === lastPageview && pageviewIndexes.length > 1,
            secondsOnPage:
                event.kind === 'pageview' && nextPageview !== undefined
                    ? Math.round((events[nextPageview]!.occurredAt - event.occurredAt) / 1000)
                    : null,
            pauseBeforeSeconds: gap >= PAUSE_SECONDS ? Math.round(gap) : null,
        };
    });
});

const topPages = computed(() => {
    const views = new Map<string, number>();

    for (const event of loaded.value?.events ?? []) {
        if (event.kind === 'pageview') {
            views.set(event.path, (views.get(event.path) ?? 0) + 1);
        }
    }

    const rows = [...views].map(([path, count]) => ({ path, views: count })).sort((a, b) => b.views - a.views);
    const maximum = Math.max(1, ...rows.map((row) => row.views));

    return rows.map((row) => ({ ...row, width: `${(row.views / maximum) * 100}%` }));
});

const deviceIcons: Record<string, Component> = { mobile: Smartphone, tablet: Tablet };

const visitorDetails = computed(() => {
    const visit = loaded.value?.visit;
    if (!visit) return [];

    return [
        { label: 'Pays', value: countryName(visit.country), icon: null, flag: flag(visit.country) },
        { label: 'Appareil', value: deviceName(visit.device), icon: deviceIcons[visit.device] ?? Monitor },
        { label: 'Navigateur', value: visit.browser || 'Inconnu', icon: Compass },
        { label: 'Système', value: visit.os || 'Inconnu', icon: AppWindow },
        { label: 'Source', value: visit.source || 'Direct', icon: Share2 },
        { label: 'Campagne', value: visit.utmCampaign || 'Aucune', icon: Megaphone },
    ];
});

function flag(country: string): string {
    if (!/^[A-Z]{2}$/i.test(country) || country.toUpperCase() === 'ZZ') return '🌐';

    return String.fromCodePoint(...[...country.toUpperCase()].map((letter) => 0x1f1a5 + letter.charCodeAt(0)));
}

function day(timestamp: number): string {
    const date = new Date(timestamp).toLocaleDateString('en-CA', { timeZone: props.site.timezone });

    return formatDate(date, { weekday: 'long', day: 'numeric', month: 'long', year: 'numeric' });
}

function clock(timestamp: number): string {
    return formatClock(timestamp, props.site.timezone);
}
</script>

<template>
    <div class="space-y-6">
        <Link
            :href="`/sites/${site.id}/sessions`"
            class="inline-flex items-center gap-1.5 text-sm text-muted-foreground hover:text-foreground"
        >
            <ArrowLeft class="size-4" aria-hidden="true" />
            Toutes les sessions
        </Link>

        <UnavailableNotice v-if="!loaded" />

        <template v-else>
            <header class="space-y-1">
                <h1 class="text-xl font-semibold tracking-tight first-letter:uppercase">
                    {{ day(loaded.visit.startedAt) }}
                </h1>
                <p class="text-sm text-muted-foreground">
                    Arrivée à
                    <span class="text-foreground tabular-nums">{{ clock(loaded.visit.startedAt) }}</span> depuis
                    <span class="text-foreground">{{ loaded.visit.source || 'Direct' }}</span>, visiteur
                    <span class="font-mono text-xs">{{ loaded.visit.visitor }}</span>
                </p>
            </header>

            <section class="overflow-hidden rounded-xl border bg-card" aria-label="Résumé de la session">
                <div class="grid grid-cols-2 gap-px bg-border lg:grid-cols-4">
                    <StatCard label="Durée" :value="formatDuration(loaded.visit.durationSeconds)" />
                    <StatCard label="Pages vues" :value="formatNumber(loaded.visit.pageviews)" />
                    <StatCard label="Pages distinctes" :value="formatNumber(topPages.length)" />
                    <StatCard label="Événements" :value="formatNumber(loaded.visit.customEvents)" />
                </div>
            </section>

            <div class="grid gap-6 lg:grid-cols-[minmax(0,1fr)_19rem]">
                <section class="rounded-xl border bg-card" aria-labelledby="journey-title">
                    <h2 id="journey-title" class="px-5 pt-4 pb-3 text-sm font-semibold">Parcours</h2>

                    <ol class="max-h-150 overflow-y-auto overscroll-contain px-5 pb-5">
                        <li v-for="(step, index) in steps" :key="`${step.event.occurredAt}-${index}`">
                            <div
                                v-if="step.pauseBeforeSeconds !== null"
                                class="flex items-center gap-3 py-2 pl-[4.75rem] text-xs text-muted-foreground"
                            >
                                <span class="h-px w-4 bg-border" aria-hidden="true" />
                                Pause de {{ formatDuration(step.pauseBeforeSeconds) }}
                                <span class="h-px flex-1 bg-border" aria-hidden="true" />
                            </div>

                            <div class="relative flex gap-3">
                                <time
                                    class="w-16 shrink-0 pt-1.5 text-right text-xs text-muted-foreground tabular-nums"
                                    :datetime="new Date(step.event.occurredAt).toISOString()"
                                >
                                    {{ clock(step.event.occurredAt) }}
                                </time>

                                <div class="relative flex flex-col items-center">
                                    <span
                                        :class="[
                                            'z-10 flex size-7 shrink-0 items-center justify-center rounded-full ring-4 ring-card',
                                            step.event.kind === 'pageview'
                                                ? 'bg-primary/12 text-primary'
                                                : 'bg-amber-500/15 text-amber-700 dark:text-amber-400',
                                        ]"
                                        aria-hidden="true"
                                    >
                                        <FileText v-if="step.event.kind === 'pageview'" class="size-3.5" />
                                        <Zap v-else class="size-3.5" />
                                    </span>
                                    <span
                                        v-if="index < steps.length - 1"
                                        class="-mb-1 w-px flex-1 bg-primary/25"
                                        aria-hidden="true"
                                    />
                                </div>

                                <div class="min-w-0 flex-1 pt-1 pb-5">
                                    <template v-if="step.event.kind === 'pageview'">
                                        <p class="flex flex-wrap items-center gap-2">
                                            <span class="min-w-0 font-medium break-all">{{ step.event.path }}</span>
                                            <span
                                                v-if="step.isEntry"
                                                class="rounded-full bg-primary/10 px-2 py-0.5 text-[0.6875rem] font-medium text-primary"
                                                >Entrée</span
                                            >
                                            <span
                                                v-if="step.isExit"
                                                class="rounded-full bg-muted px-2 py-0.5 text-[0.6875rem] font-medium text-muted-foreground"
                                                >Sortie</span
                                            >
                                        </p>
                                        <KeyValueList
                                            v-if="step.event.query"
                                            :entries="queryEntries(step.event.query)"
                                            class="mt-1.5"
                                        />
                                        <p
                                            v-if="step.secondsOnPage !== null || step.views > 1"
                                            class="mt-1 text-xs text-muted-foreground"
                                        >
                                            <template v-if="step.secondsOnPage !== null"
                                                >{{ formatDuration(step.secondsOnPage) }} sur la page</template
                                            >
                                            <template v-if="step.views > 1">
                                                ({{ step.views }} vues regroupées)</template
                                            >
                                        </p>
                                    </template>

                                    <div v-else class="rounded-lg border border-amber-500/25 bg-amber-500/6 px-3 py-2">
                                        <p class="flex flex-wrap items-baseline gap-x-2">
                                            <span class="font-mono text-sm font-medium">{{ step.event.name }}</span>
                                            <span class="text-xs break-all text-muted-foreground"
                                                >sur <PageAddress :path="step.event.path" :query="step.event.query"
                                            /></span>
                                        </p>
                                        <KeyValueList
                                            v-if="step.event.props.length"
                                            :entries="step.event.props"
                                            class="mt-1.5"
                                        />
                                    </div>
                                </div>
                            </div>
                        </li>
                    </ol>
                </section>

                <div class="flex flex-col gap-6 [&>:last-child]:flex-1">
                    <section class="rounded-xl border bg-card px-5 py-4" aria-labelledby="visitor-title">
                        <h2 id="visitor-title" class="pb-3 text-sm font-semibold">Visiteur</h2>
                        <dl class="space-y-2.5 text-sm">
                            <div v-for="detail in visitorDetails" :key="detail.label" class="flex items-center gap-3">
                                <span
                                    class="flex size-7 shrink-0 items-center justify-center rounded-md bg-muted text-muted-foreground"
                                    aria-hidden="true"
                                >
                                    <span v-if="detail.flag" class="text-sm leading-none">{{ detail.flag }}</span>
                                    <component :is="detail.icon" v-else class="size-3.5" />
                                </span>
                                <dt class="text-muted-foreground">{{ detail.label }}</dt>
                                <dd class="ml-auto min-w-0 truncate text-right font-medium" :title="detail.value">
                                    {{ detail.value }}
                                </dd>
                            </div>
                        </dl>
                    </section>

                    <section
                        v-if="topPages.length"
                        class="rounded-xl border bg-card px-3 py-4"
                        aria-labelledby="top-pages-title"
                    >
                        <h2 id="top-pages-title" class="px-2 pb-2 text-sm font-semibold">Pages les plus vues</h2>
                        <ol class="max-h-80 space-y-0.5 overflow-y-auto overscroll-contain text-sm">
                            <li v-for="page in topPages" :key="page.path" class="group flex items-center gap-3">
                                <div class="relative flex h-8 min-w-0 flex-1 items-center rounded-md">
                                    <span
                                        class="absolute inset-y-0 left-0 rounded-md bg-primary/10 transition-colors group-hover:bg-primary/15"
                                        :style="{ width: page.width }"
                                        aria-hidden="true"
                                    />
                                    <span class="relative truncate px-2" :title="page.path">{{ page.path }}</span>
                                </div>
                                <span class="w-6 shrink-0 pr-2 text-right font-medium tabular-nums">
                                    {{ page.views }}
                                </span>
                            </li>
                        </ol>
                    </section>

                    <section class="rounded-xl border bg-card px-3 py-4" aria-labelledby="same-day-title">
                        <div class="px-2 pb-2">
                            <h2 id="same-day-title" class="text-sm font-semibold">Ses sessions ce jour-là</h2>
                            <p class="text-xs text-muted-foreground">
                                Le visiteur n'est pas reconnu d'un jour à l'autre.
                            </p>
                        </div>
                        <ul class="space-y-0.5 text-sm">
                            <li v-for="other in loaded.sameDayVisits" :key="other.id">
                                <span
                                    v-if="other.id === loaded.visit.id"
                                    class="flex items-center justify-between gap-3 rounded-md bg-primary/10 px-2 py-1.5 text-primary"
                                    aria-current="page"
                                >
                                    <span class="tabular-nums">{{ clock(other.startedAt) }}</span>
                                    <span class="truncate text-xs font-medium">Cette session</span>
                                </span>
                                <Link
                                    v-else
                                    :href="`/sites/${site.id}/sessions/${other.id}`"
                                    class="flex items-center justify-between gap-3 rounded-md px-2 py-1.5 hover:bg-muted"
                                >
                                    <span class="tabular-nums">{{ clock(other.startedAt) }}</span>
                                    <span class="truncate text-xs text-muted-foreground">
                                        {{ other.pageviews }} page{{ other.pageviews > 1 ? 's' : '' }},
                                        {{ other.entryPage }}
                                    </span>
                                </Link>
                            </li>
                        </ul>
                    </section>
                </div>
            </div>
        </template>
    </div>
</template>
