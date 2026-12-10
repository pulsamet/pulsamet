<script setup lang="ts">
import SeriesChart from '@/components/SeriesChart.vue';
import SkeletonBlock from '@/components/SkeletonBlock.vue';
import MonitorStateBadge from '@/components/MonitorStateBadge.vue';
import StatCard from '@/components/StatCard.vue';
import { Alert, AlertDescription } from '@/components/ui/alert';
import AppLayout from '@/layouts/AppLayout.vue';
import { formatNumber } from '@/lib/format';
import { formatInstant, formatLongDuration } from '@/lib/monitoring';
import type {
    CloudflareImpact,
    CloudflareImpactSeries,
    MonitorImpact,
    MonitorIncident,
    MonitorSummary,
} from '@/types/monitoring';
import { Deferred, Link } from '@inertiajs/vue3';
import { Info } from '@lucide/vue';
import { computed } from 'vue';

defineOptions({ layout: AppLayout });

const props = defineProps<{
    monitor: MonitorSummary;
    incident: MonitorIncident;
    impact: MonitorImpact;
    cloudflare?: CloudflareImpact | null;
}>();

const charts = [
    { key: 'requests', title: 'Requêtes Cloudflare', unit: 'Requêtes', color: 'var(--chart-1)' },
    { key: 'visits', title: 'Visites Cloudflare', unit: 'Visites', color: 'var(--chart-1)' },
    {
        key: 'errors5xx',
        title: 'Erreurs 5xx renvoyées par Cloudflare',
        unit: 'Erreurs 5xx',
        color: 'var(--destructive)',
    },
    {
        key: 'errors52x',
        title: "Dont erreurs 52x (serveur d'origine)",
        unit: 'Erreurs 52x',
        color: 'var(--destructive)',
    },
    { key: 'blocked', title: 'Événements bloqués', unit: 'Bloqués', color: 'var(--chart-2)' },
] as const;

const hour = (slot: number) => new Date(slot).toLocaleTimeString('fr-FR', { hour: '2-digit', minute: '2-digit' });
const day = (value: string | number) =>
    new Date(value).toLocaleString('fr-FR', { dateStyle: 'medium', timeStyle: 'short' });

function points(slots: number[], series: CloudflareImpactSeries) {
    return slots.map((slot, index) => ({
        label: hour(slot),
        detail: day(slot),
        value: series.values[index] ?? null,
        reference: series.reference === null ? undefined : (series.reference[index] ?? null),
    }));
}

const cloudflareImpact = computed(() => {
    const value = props.cloudflare;

    return value && 'available' in value ? value : null;
});
</script>

<template>
    <header class="space-y-1">
        <Link :href="`/monitors/${monitor.id}`" class="text-sm text-muted-foreground hover:text-foreground">
            {{ monitor.name }}
        </Link>
        <div class="flex flex-wrap items-center gap-3">
            <h1 class="text-xl font-semibold tracking-tight">Impact de l'incident</h1>
            <MonitorStateBadge :state="monitor.displayState" />
        </div>
        <p class="text-sm text-muted-foreground">
            Du {{ formatInstant(incident.firstFailureAt) }}
            <template v-if="incident.endedAt !== null">au {{ formatInstant(incident.endedAt) }}</template>
            <template v-else>(en cours)</template>
            · {{ formatLongDuration(incident.durationMs) }}
        </p>
        <p v-if="incident.error" class="text-sm text-destructive">{{ incident.error }}</p>
    </header>

    <section v-if="impact.estimate.status === 'available'" class="space-y-4" aria-label="Estimation">
        <div class="rounded-xl border p-5">
            <p class="text-sm text-muted-foreground">Visites potentiellement perdues</p>
            <p class="mt-1 text-3xl font-semibold tracking-tight tabular-nums">
                ~{{ formatNumber(Math.round(impact.estimate.lost)) }}
            </p>
            <p class="text-sm text-muted-foreground tabular-nums">
                Fourchette : {{ formatNumber(Math.round(impact.estimate.lost_low)) }} à
                {{ formatNumber(Math.round(impact.estimate.lost_high)) }}
            </p>
        </div>

        <div class="overflow-hidden rounded-xl border bg-card">
            <div class="grid grid-cols-2 gap-px bg-border lg:grid-cols-4">
                <StatCard label="Trafic attendu" :value="formatNumber(Math.round(impact.estimate.expected))" />
                <StatCard label="Trafic observé" :value="formatNumber(Math.round(impact.estimate.observed))" />
                <StatCard label="Créneaux analysés" :value="formatNumber(impact.estimate.slots)" />
                <StatCard label="Périodes comparables" :value="formatNumber(impact.estimate.comparables)" />
            </div>
        </div>

        <dl class="space-y-1 text-sm">
            <div v-if="impact.period" class="flex flex-wrap gap-x-2">
                <dt class="text-muted-foreground">Période analysée :</dt>
                <dd>{{ day(impact.period.from) }} - {{ day(impact.period.to) }}</dd>
            </div>
            <div v-if="impact.reference" class="flex flex-wrap gap-x-2">
                <dt class="text-muted-foreground">Période de référence :</dt>
                <dd>
                    {{ day(impact.reference.from) }} - {{ day(impact.reference.to) }} ({{
                        impact.reference.weeks
                    }}
                    semaine{{ impact.reference.weeks > 1 ? 's' : '' }})
                </dd>
            </div>
            <div v-if="impact.slotMinutes" class="flex flex-wrap gap-x-2">
                <dt class="text-muted-foreground">Taille des créneaux :</dt>
                <dd>{{ impact.slotMinutes }} min</dd>
            </div>
            <p v-if="impact.mergedIncidents" class="text-muted-foreground">
                Plusieurs incidents proches ont été regroupés pour cette estimation.
            </p>
        </dl>
    </section>

    <section v-else class="rounded-xl border border-dashed px-6 py-10 text-center">
        <p class="font-medium">Estimation indisponible</p>
        <p class="mt-1 text-sm text-muted-foreground">{{ impact.estimate.reason }}</p>
    </section>

    <Deferred data="cloudflare">
        <template #fallback>
            <SkeletonBlock height="h-48" />
        </template>

        <section v-if="cloudflareImpact?.available" class="space-y-4" aria-label="Cloudflare pendant l'incident">
            <div>
                <h2 class="text-base font-semibold">Ce que Cloudflare a observé</h2>
                <p class="text-sm text-muted-foreground">
                    Créneaux de {{ cloudflareImpact.slotMinutes }} min, 30 min avant et après l'incident. Chaque courbe
                    a son échelle : les requêtes Cloudflare ne sont pas des visites.
                </p>
            </div>

            <ul v-if="cloudflareImpact.facts.length" class="list-disc space-y-1 pl-5 text-sm">
                <li v-for="fact in cloudflareImpact.facts" :key="fact">{{ fact }}</li>
            </ul>

            <div class="grid gap-4 xl:grid-cols-2">
                <div v-for="chart in charts" :key="chart.key" class="rounded-xl border bg-card px-3 pt-4 pb-3 sm:px-5">
                    <h3 class="px-2 pb-2 text-sm font-semibold">{{ chart.title }}</h3>
                    <SeriesChart
                        :points="points(cloudflareImpact.slots, cloudflareImpact.series[chart.key])"
                        :unit="chart.unit"
                        :color="chart.color"
                        :reference-label="`Moyenne des mêmes créneaux (${cloudflareImpact.referenceWeeks} semaines)`"
                    />
                    <p
                        v-if="
                            (chart.key === 'requests' || chart.key === 'visits' || chart.key === 'errors5xx') &&
                            cloudflareImpact.series[chart.key].reference === null
                        "
                        class="px-2 pt-1 text-xs text-muted-foreground"
                    >
                        Comparaison indisponible : pas assez d'historique Cloudflare.
                    </p>
                </div>
            </div>

            <p class="text-xs text-muted-foreground">{{ cloudflareImpact.notice }}</p>
        </section>
        <p
            v-else-if="cloudflareImpact"
            class="rounded-xl border border-dashed px-6 py-6 text-center text-sm text-muted-foreground"
        >
            {{ cloudflareImpact.reason }}
        </p>
        <p
            v-else-if="cloudflare && 'unavailable' in cloudflare"
            class="rounded-xl border border-dashed px-6 py-6 text-center text-sm text-muted-foreground"
        >
            Les données Cloudflare sont momentanément indisponibles.
        </p>
    </Deferred>

    <Alert>
        <Info />
        <AlertDescription>{{ impact.notice }}</AlertDescription>
    </Alert>
</template>
