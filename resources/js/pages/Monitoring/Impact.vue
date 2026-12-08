<script setup lang="ts">
import MonitorStateBadge from '@/components/MonitorStateBadge.vue';
import StatCard from '@/components/StatCard.vue';
import { Alert, AlertDescription } from '@/components/ui/alert';
import AppLayout from '@/layouts/AppLayout.vue';
import { formatNumber } from '@/lib/format';
import { formatInstant, formatLongDuration } from '@/lib/monitoring';
import type { MonitorImpact, MonitorIncident, MonitorSummary } from '@/types/monitoring';
import { Link } from '@inertiajs/vue3';
import { Info } from '@lucide/vue';

defineOptions({ layout: AppLayout });

defineProps<{ monitor: MonitorSummary; incident: MonitorIncident; impact: MonitorImpact }>();

const day = (value: string) => new Date(value).toLocaleString('fr-FR', { dateStyle: 'medium', timeStyle: 'short' });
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

    <Alert>
        <Info />
        <AlertDescription>{{ impact.notice }}</AlertDescription>
    </Alert>
</template>
