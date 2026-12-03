<script setup lang="ts">
import { Link } from '@inertiajs/vue3';
import { ArrowLeft, FileText, Zap } from '@lucide/vue';
import UnavailableNotice from '@/components/UnavailableNotice.vue';
import AppLayout from '@/layouts/AppLayout.vue';
import { countryName, deviceName, formatClock, formatDate, formatDuration } from '@/lib/format';
import type { DashboardSite, Journey, Unavailable } from '@/types/dashboard';

defineOptions({ layout: AppLayout });

const props = defineProps<{
    site: DashboardSite;
    journey: Journey | Unavailable;
}>();

function isUnavailable(journey: Journey | Unavailable): journey is Unavailable {
    return 'unavailable' in journey;
}

function day(timestamp: number): string {
    const date = new Date(timestamp).toLocaleDateString('en-CA', { timeZone: props.site.timezone });

    return formatDate(date, { weekday: 'long', day: 'numeric', month: 'long', year: 'numeric' });
}

function topPages(journey: Journey): { path: string; views: number }[] {
    const views = new Map<string, number>();

    for (const event of journey.events) {
        if (event.kind === 'pageview') {
            views.set(event.path, (views.get(event.path) ?? 0) + 1);
        }
    }

    return [...views].map(([path, count]) => ({ path, views: count })).sort((a, b) => b.views - a.views);
}

function details(journey: Journey): { label: string; value: string }[] {
    const visit = journey.visit;

    return [
        { label: 'Durée', value: formatDuration(visit.durationSeconds) },
        { label: 'Pages vues', value: String(visit.pageviews) },
        { label: 'Événements', value: String(visit.customEvents) },
        { label: 'Source', value: visit.source },
        { label: 'Campagne', value: visit.utmCampaign || 'Aucune' },
        { label: 'Pays', value: countryName(visit.country) },
        { label: 'Appareil', value: deviceName(visit.device) },
        { label: 'Navigateur', value: visit.browser },
        { label: 'Système', value: visit.os },
    ];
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

        <UnavailableNotice v-if="isUnavailable(journey)" />

        <template v-else>
            <header class="space-y-1">
                <h1 class="text-xl font-semibold tracking-tight">Session du {{ day(journey.visit.startedAt) }}</h1>
                <p class="text-sm text-muted-foreground">
                    Visiteur {{ journey.visit.visitor }}, arrivé à
                    {{ formatClock(journey.visit.startedAt, site.timezone) }}
                </p>
            </header>

            <div class="grid gap-6 lg:grid-cols-[minmax(0,1fr)_18rem]">
                <section class="rounded-xl border bg-card" aria-labelledby="journey-title">
                    <h2 id="journey-title" class="px-5 pt-4 pb-2 text-sm font-semibold">Parcours</h2>

                    <ol class="px-5 pb-4">
                        <li
                            v-for="(event, index) in journey.events"
                            :key="`${event.occurredAt}-${index}`"
                            class="relative flex gap-4 pb-5 last:pb-0"
                        >
                            <span
                                v-if="index < journey.events.length - 1"
                                class="absolute top-8 bottom-0 left-[0.9375rem] w-px bg-border"
                                aria-hidden="true"
                            />
                            <span
                                :class="[
                                    'relative flex size-8 shrink-0 items-center justify-center rounded-full',
                                    event.kind === 'pageview'
                                        ? 'bg-primary/10 text-primary'
                                        : 'bg-amber-500/12 text-amber-700 dark:text-amber-400',
                                ]"
                                aria-hidden="true"
                            >
                                <FileText v-if="event.kind === 'pageview'" class="size-4" />
                                <Zap v-else class="size-4" />
                            </span>

                            <div class="min-w-0 flex-1 pt-1">
                                <p class="flex flex-wrap items-baseline gap-x-3 gap-y-0.5">
                                    <span class="min-w-0 font-medium break-all">
                                        <template v-if="event.kind === 'pageview'">{{ event.path }}</template>
                                        <template v-else>Événement « {{ event.name }} »</template>
                                    </span>
                                    <span class="text-xs text-muted-foreground tabular-nums">
                                        {{ formatClock(event.occurredAt, site.timezone) }}
                                    </span>
                                </p>
                                <p v-if="event.kind === 'custom'" class="text-xs text-muted-foreground">
                                    sur {{ event.path }}
                                </p>
                                <ul v-if="event.props.length" class="mt-1.5 flex flex-wrap gap-1.5">
                                    <li
                                        v-for="prop in event.props"
                                        :key="prop.key"
                                        class="rounded-md bg-muted px-1.5 py-0.5 text-xs"
                                    >
                                        <span class="text-muted-foreground">{{ prop.key }} :</span> {{ prop.value }}
                                    </li>
                                </ul>
                            </div>
                        </li>
                    </ol>
                </section>

                <div class="space-y-6">
                    <section class="rounded-xl border bg-card px-5 py-4" aria-labelledby="visit-details-title">
                        <h2 id="visit-details-title" class="pb-2 text-sm font-semibold">Détails</h2>
                        <dl class="space-y-2 text-sm">
                            <div
                                v-for="detail in details(journey)"
                                :key="detail.label"
                                class="flex justify-between gap-4"
                            >
                                <dt class="text-muted-foreground">{{ detail.label }}</dt>
                                <dd class="min-w-0 truncate text-right font-medium">{{ detail.value }}</dd>
                            </div>
                        </dl>
                    </section>

                    <section
                        v-if="journey.visit.pageviews"
                        class="rounded-xl border bg-card px-5 py-4"
                        aria-labelledby="top-pages-title"
                    >
                        <h2 id="top-pages-title" class="pb-2 text-sm font-semibold">Top pages</h2>
                        <ol class="space-y-2 text-sm">
                            <li v-for="page in topPages(journey)" :key="page.path" class="flex justify-between gap-4">
                                <span class="min-w-0 truncate" :title="page.path">{{ page.path }}</span>
                                <span class="shrink-0 font-medium tabular-nums">
                                    {{ page.views }} vue{{ page.views > 1 ? 's' : '' }}
                                </span>
                            </li>
                        </ol>
                    </section>

                    <section class="rounded-xl border bg-card px-5 py-4" aria-labelledby="same-day-title">
                        <h2 id="same-day-title" class="text-sm font-semibold">Sessions de ce visiteur ce jour-là</h2>
                        <p class="pb-2 text-xs text-muted-foreground">
                            Le visiteur n'est pas reconnu d'un jour à l'autre.
                        </p>
                        <ul class="space-y-1 text-sm">
                            <li v-for="other in journey.sameDayVisits" :key="other.id">
                                <span
                                    v-if="other.id === journey.visit.id"
                                    class="flex justify-between gap-3 rounded-md bg-primary/10 px-2 py-1.5 text-primary"
                                    aria-current="page"
                                >
                                    <span class="tabular-nums">{{ formatClock(other.startedAt, site.timezone) }}</span>
                                    <span class="truncate">Cette session</span>
                                </span>
                                <Link
                                    v-else
                                    :href="`/sites/${site.id}/sessions/${other.id}`"
                                    class="flex justify-between gap-3 rounded-md px-2 py-1.5 hover:bg-muted"
                                >
                                    <span class="tabular-nums">{{ formatClock(other.startedAt, site.timezone) }}</span>
                                    <span class="truncate text-muted-foreground">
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
