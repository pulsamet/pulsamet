<script setup lang="ts">
import { usePoll } from '@inertiajs/vue3';
import { computed } from 'vue';
import AppLayout from '@/layouts/AppLayout.vue';
import { formatBytes, formatDuration, formatNumber, formatPercent } from '@/lib/format';
import type { AnalyticsUsage, PostgresUsage, ProcessUsage } from '@/types';
import type { Unavailable } from '@/types/dashboard';

defineOptions({ layout: AppLayout });

const props = defineProps<{
    checkedAt: number;
    processes: ProcessUsage[];
    postgres: PostgresUsage;
    clickhouse: AnalyticsUsage | Unavailable;
}>();

usePoll(15_000);

const STALE_AFTER_MS = 2 * 60 * 1000;

const processNames: Record<ProcessUsage['process'], { name: string; role: string }> = {
    server: { name: 'Serveur web', role: 'Tableau de bord et collecte des événements' },
    worker: { name: 'Worker', role: 'Tâches en file, comme la suppression des données' },
    scheduler: { name: 'Planificateur', role: 'Envoi des événements vers ClickHouse et purges' },
};

const analytics = computed(() => ('unavailable' in props.clickhouse ? null : props.clickhouse));

const totalMemory = computed(
    () =>
        props.processes.reduce((total, process) => total + (process.memoryBytes ?? 0), 0) +
        (analytics.value?.memoryBytes ?? 0),
);

function isStale(process: ProcessUsage): boolean {
    return process.recordedAt === null || props.checkedAt - process.recordedAt > STALE_AFTER_MS;
}

function lastSeen(process: ProcessUsage): string {
    if (process.recordedAt === null) {
        return 'Aucun relevé';
    }

    return `Relevé il y a ${formatDuration(Math.max(0, (props.checkedAt - process.recordedAt) / 1000))}`;
}
</script>

<template>
    <header class="space-y-1">
        <h1 class="text-xl font-semibold tracking-tight">Ressources</h1>
        <p class="text-sm text-muted-foreground">
            Mémoire et processeur utilisés par Pulsamet sur ce serveur, mis à jour toutes les 15 secondes.
        </p>
    </header>

    <section class="rounded-xl border bg-card px-5 py-4" aria-labelledby="total-title">
        <h2 id="total-title" class="text-sm text-muted-foreground">Mémoire utilisée</h2>
        <p class="mt-1 text-3xl font-semibold tracking-tight tabular-nums">{{ formatBytes(totalMemory) }}</p>
        <p class="mt-1 text-xs text-muted-foreground">
            Serveur web, worker, planificateur et ClickHouse. Le cache disque de Linux, libéré au besoin, n'est pas
            compté. PostgreSQL non plus : il ne publie pas sa mémoire.
        </p>
    </section>

    <section class="rounded-xl border bg-card" aria-labelledby="processes-title">
        <h2 id="processes-title" class="px-5 pt-4 pb-2 text-sm font-semibold">Processus Pulsamet</h2>
        <ul class="divide-y">
            <li
                v-for="process in processes"
                :key="process.process"
                class="grid gap-x-6 gap-y-1 px-5 py-3.5 text-sm sm:grid-cols-[minmax(0,1fr)_7rem_7rem] sm:items-center"
            >
                <span class="min-w-0">
                    <span class="block font-medium">{{ processNames[process.process].name }}</span>
                    <span class="block text-xs text-muted-foreground">
                        {{ processNames[process.process].role }}.
                        <span :class="isStale(process) ? 'text-amber-700 dark:text-amber-400' : ''">
                            {{ isStale(process) ? `${lastSeen(process)} : processus arrêté ?` : lastSeen(process) }}
                        </span>
                    </span>
                </span>
                <span class="tabular-nums sm:text-right">
                    <span class="text-xs text-muted-foreground sm:hidden">Mémoire </span>
                    {{ process.memoryBytes === null ? '-' : formatBytes(process.memoryBytes) }}
                </span>
                <span class="tabular-nums sm:text-right">
                    <span class="text-xs text-muted-foreground sm:hidden">CPU </span>
                    {{ process.cpuPercent === null ? '-' : formatPercent(process.cpuPercent) }}
                </span>
            </li>
        </ul>
    </section>

    <div class="grid gap-6 md:grid-cols-2">
        <section class="rounded-xl border bg-card px-5 py-4" aria-labelledby="clickhouse-title">
            <h2 id="clickhouse-title" class="pb-2 text-sm font-semibold">ClickHouse</h2>
            <p v-if="!analytics" class="text-sm text-muted-foreground">
                ClickHouse ne répond pas : ses chiffres sont indisponibles pour le moment.
            </p>
            <dl v-else class="space-y-2 text-sm">
                <div class="flex justify-between gap-4">
                    <dt class="text-muted-foreground">Mémoire</dt>
                    <dd class="font-medium tabular-nums">{{ formatBytes(analytics.memoryBytes) }}</dd>
                </div>
                <div class="flex justify-between gap-4">
                    <dt class="text-muted-foreground">CPU (dernière seconde)</dt>
                    <dd class="font-medium tabular-nums">{{ formatPercent(analytics.cpuPercent) }}</dd>
                </div>
                <div class="flex justify-between gap-4">
                    <dt class="text-muted-foreground">Données sur disque</dt>
                    <dd class="font-medium tabular-nums">{{ formatBytes(analytics.diskBytes) }}</dd>
                </div>
                <div class="flex justify-between gap-4">
                    <dt class="text-muted-foreground">Événements stockés</dt>
                    <dd class="font-medium tabular-nums">{{ formatNumber(analytics.events) }}</dd>
                </div>
                <div class="flex justify-between gap-4">
                    <dt class="text-muted-foreground">Démarré depuis</dt>
                    <dd class="font-medium tabular-nums">{{ formatDuration(analytics.uptimeSeconds) }}</dd>
                </div>
            </dl>
        </section>

        <section class="rounded-xl border bg-card px-5 py-4" aria-labelledby="postgres-title">
            <h2 id="postgres-title" class="pb-2 text-sm font-semibold">PostgreSQL</h2>
            <dl class="space-y-2 text-sm">
                <div class="flex justify-between gap-4">
                    <dt class="text-muted-foreground">Taille de la base</dt>
                    <dd class="font-medium tabular-nums">{{ formatBytes(postgres.databaseBytes) }}</dd>
                </div>
                <div class="flex justify-between gap-4">
                    <dt class="text-muted-foreground">Événements en attente d'envoi</dt>
                    <dd class="font-medium tabular-nums">{{ formatNumber(postgres.pendingEvents) }}</dd>
                </div>
            </dl>
            <p class="mt-3 text-xs text-muted-foreground">
                Les événements reçus attendent ici quelques secondes avant de partir vers ClickHouse. Un nombre qui
                grimpe signale que l'envoi ne suit plus.
            </p>
        </section>
    </div>
</template>
