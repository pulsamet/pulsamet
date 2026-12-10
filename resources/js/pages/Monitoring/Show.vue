<script setup lang="ts">
import EmptyState from '@/components/EmptyState.vue';
import MonitorLatencyChart from '@/components/MonitorLatencyChart.vue';
import MonitorStateBadge from '@/components/MonitorStateBadge.vue';
import StatCard from '@/components/StatCard.vue';
import { Alert, AlertDescription } from '@/components/ui/alert';
import CodeBlock from '@/components/CodeBlock.vue';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/table';
import AppLayout from '@/layouts/AppLayout.vue';
import { formatNumber } from '@/lib/format';
import {
    fetchJson,
    formatAvailability,
    formatInstant,
    formatInterval,
    formatLatency,
    formatLongDuration,
    RateLimitedError,
    runManualTest,
    typeLabels,
} from '@/lib/monitoring';
import type { MonitorTestResult } from '@/lib/monitoring';
import { urlWith } from '@/lib/url';
import type {
    LatencyPoint,
    MonitorCertificate,
    MonitorCheck,
    MonitorDay,
    MonitorDomain,
    MonitorIncident,
    MonitorNotification,
    MonitorStats,
    MonitorSummary,
    RealUserLatencyPoint,
} from '@/types/monitoring';
import { Link, router, usePoll } from '@inertiajs/vue3';
import { ChevronDown, LoaderCircle, Pause, Pencil, Play, TriangleAlert, Zap } from '@lucide/vue';
import { computed, onBeforeUnmount, ref, watch } from 'vue';

defineOptions({ layout: AppLayout });

const props = defineProps<{
    monitor: MonitorSummary;
    range: '24h' | '7d' | '30d' | '90d';
    timezone: string;
    stats: MonitorStats;
    days: MonitorDay[];
    latency: LatencyPoint[];
    incidents: MonitorIncident[];
    checks: MonitorCheck[];
    certificate: MonitorCertificate | null;
    domain: MonitorDomain | null;
    notifications: MonitorNotification[];
    canUpdate: boolean;
    heartbeatUrl: string | null;
    realUserLatency?: RealUserLatencyPoint[] | null;
}>();

const ranges = [
    { key: '24h', label: '24 h' },
    { key: '7d', label: '7 jours' },
    { key: '30d', label: '30 jours' },
    { key: '90d', label: '90 jours' },
] as const;

function selectRange(key: string) {
    router.get(
        urlWith(`/monitors/${props.monitor.id}`, { range: key }),
        {},
        {
            only: ['range', 'stats', 'latency', 'incidents', 'realUserLatency'],
            preserveState: true,
            preserveScroll: true,
            replace: true,
        },
    );
}

usePoll(30_000);

const at = (value: string | number | null) => formatInstant(value);

function togglePause() {
    const url = `/monitors/${props.monitor.id}/pause`;

    if (props.monitor.enabled) {
        router.post(url, {}, { preserveScroll: true });
    } else {
        router.delete(url, { preserveScroll: true });
    }
}

const confirmingDeletion = ref(false);

function destroy() {
    router.delete(`/monitors/${props.monitor.id}`);
}

type TestState =
    | { phase: 'idle' }
    | { phase: 'running'; result: MonitorTestResult | null }
    | { phase: 'finished'; result: MonitorTestResult }
    | { phase: 'failed'; message: string };

const test = ref<TestState>({ phase: 'idle' });
let cancelled = false;

onBeforeUnmount(() => (cancelled = true));

async function startTest() {
    test.value = { phase: 'running', result: null };

    try {
        await runManualTest(
            props.monitor.id,
            (result) => {
                test.value =
                    result.status === 'done' || result.status === 'skipped'
                        ? { phase: 'finished', result }
                        : { phase: 'running', result };
            },
            () => cancelled,
        );
    } catch (error) {
        test.value = {
            phase: 'failed',
            message:
                error instanceof RateLimitedError
                    ? 'Attendez quelques secondes avant de relancer un test.'
                    : "Le test n'a pas pu aboutir. Réessayez dans un instant.",
        };
    }
}

const outcomeLabels: Record<string, { label: string; class: string }> = {
    up: { label: 'Succès', class: 'text-success' },
    down: { label: 'Échec', class: 'text-destructive' },
    unknown: { label: 'Inconnu', class: 'text-muted-foreground' },
};

const dayColors: Record<string, string> = {
    up: 'bg-success',
    down: 'bg-destructive',
    partial: 'bg-chart-3',
    unknown: 'bg-muted-foreground/40',
};

const dayLabels: Record<string, string> = {
    up: 'Opérationnel',
    down: 'En panne',
    partial: 'Partiellement dégradé',
    unknown: 'Aucune donnée',
};

const timeline = computed(() => {
    const known = new Map(props.days.map((day) => [day.day, day]));
    const last = props.days.at(-1)?.day;

    if (last === undefined) {
        return [];
    }

    const end = Date.parse(`${last}T00:00:00Z`);

    return Array.from({ length: 90 }, (_, index) => {
        const day = new Date(end - (89 - index) * 86_400_000).toISOString().slice(0, 10);

        return known.get(day) ?? { day, up: 0, down: 0, unknown: 0, availability: null, status: 'unknown' as const };
    });
});

function dayTitle(day: MonitorDay): string {
    const date = new Date(`${day.day}T00:00:00Z`).toLocaleDateString('fr-FR', { dateStyle: 'long', timeZone: 'UTC' });

    return `${date} : ${dayLabels[day.status]}${day.availability === null ? '' : ` (${formatAvailability(day.availability)})`}`;
}

const certificateStates = {
    valid: { label: 'Valide', class: 'text-success' },
    expiring: { label: 'Expire bientôt', class: 'text-chart-3' },
    expired: { label: 'Expiré', class: 'text-destructive' },
    invalid: { label: 'Invalide', class: 'text-destructive' },
} as const;

const domainStates: Record<string, { label: string; class: string }> = {
    valid: { label: 'Valide', class: 'text-success' },
    expiring: { label: 'Expire bientôt', class: 'text-chart-3' },
    expired: { label: 'Expiré', class: 'text-destructive' },
    unknown: { label: 'Inconnu', class: 'text-muted-foreground' },
};

const domainPending = computed(() => props.domain !== null && props.domain.checkedAt === null);
const domainPoll = usePoll(5000, { only: ['domain'] }, { autoStart: false });
watch(domainPending, (pending) => (pending ? domainPoll.start() : domainPoll.stop()), { immediate: true });

const expiry = (value: string | null) =>
    value === null ? 'Inconnue' : new Date(value).toLocaleDateString('fr-FR', { dateStyle: 'long' });

function remaining(value: string | null): string {
    if (value === null) {
        return '';
    }

    const days = Math.floor((new Date(value).getTime() - Date.now()) / 86_400_000);

    if (days < 0) {
        return 'expiré';
    }

    return days === 0 ? "expire aujourd'hui" : `expire dans ${days} jour${days > 1 ? 's' : ''}`;
}

const expiryOpen = ref(false);

const kindLabels = { periodic: 'Périodique', retry: 'Nouvelle tentative', manual: 'Manuel' } as const;

const notificationStatuses = {
    pending: 'En attente',
    sent: 'Envoyée',
    failed: 'Échec',
    cancelled: 'Annulée',
} as const;

const loadedChecks = ref<MonitorCheck[]>(props.checks);
const checksPage = ref(1);
const checksTotal = ref<number | null>(null);
const loadingChecks = ref(false);
const checksFailed = ref(false);

watch(
    () => props.checks,
    (checks) => {
        loadedChecks.value = checks;
        checksPage.value = 1;
        checksTotal.value = null;
    },
);

const hasMoreChecks = computed(() =>
    checksTotal.value === null ? props.checks.length > 0 : loadedChecks.value.length < checksTotal.value,
);

async function loadMoreChecks() {
    loadingChecks.value = true;
    checksFailed.value = false;

    try {
        const response = await fetchJson<{ data: MonitorCheck[]; page: number; perPage: number; total: number }>(
            `/monitors/${props.monitor.id}/checks?page=${checksPage.value + 1}`,
        );

        loadedChecks.value = [...loadedChecks.value, ...response.data];
        checksPage.value = response.page;
        checksTotal.value = response.total;
    } catch {
        checksFailed.value = true;
    } finally {
        loadingChecks.value = false;
    }
}

const latencyStats = computed(() => props.stats.latency);
const detailsOpen = ref(false);
</script>

<template>
    <header class="space-y-4">
        <div class="flex flex-wrap items-start justify-between gap-x-6 gap-y-3">
            <div class="min-w-0 space-y-1">
                <Link href="/monitors" class="text-sm text-muted-foreground hover:text-foreground">Monitoring</Link>
                <div class="flex flex-wrap items-center gap-3">
                    <h1 class="text-xl font-semibold tracking-tight">{{ monitor.name }}</h1>
                    <MonitorStateBadge :state="monitor.displayState" />
                    <Badge v-if="monitor.importBatchId" variant="outline">Importé</Badge>
                </div>
                <p class="text-sm text-muted-foreground">
                    {{ typeLabels[monitor.type] }} {{ monitor.method }}
                    <span class="font-mono">{{ monitor.target }}</span>
                    · toutes les {{ formatInterval(monitor.intervalSeconds) }}
                </p>
                <p class="text-xs text-muted-foreground">
                    Dernière vérification : {{ at(monitor.lastCheckAt) }}
                    <template v-if="monitor.enabled">· Prochaine : {{ at(monitor.nextCheckAt) }}</template>
                </p>
                <p v-if="!monitor.enabled" class="text-sm text-muted-foreground">
                    {{
                        monitor.pausedUntil
                            ? `En pause jusqu'au ${at(monitor.pausedUntil)} : la surveillance reprendra toute seule.`
                            : 'En pause : aucune vérification ni alerte tant que vous ne reprenez pas.'
                    }}
                </p>
                <p v-if="monitor.lastError" class="text-sm text-destructive">{{ monitor.lastError }}</p>
            </div>

            <div v-if="canUpdate" class="flex flex-wrap items-center gap-2">
                <Button variant="outline" as-child>
                    <Link :href="`/monitors/${monitor.id}/edit`"><Pencil /> Modifier</Link>
                </Button>
                <Button variant="outline" @click="togglePause">
                    <template v-if="monitor.enabled"><Pause /> Mettre en pause</template>
                    <template v-else><Play /> Reprendre</template>
                </Button>
                <Button
                    v-if="monitor.type !== 'heartbeat'"
                    variant="outline"
                    :disabled="test.phase === 'running'"
                    @click="startTest"
                >
                    <Zap /> Tester maintenant
                </Button>
                <Button v-if="!confirmingDeletion" variant="destructive" @click="confirmingDeletion = true">
                    Supprimer
                </Button>
            </div>
        </div>

        <section v-if="heartbeatUrl" class="space-y-3 rounded-xl border p-4" aria-label="Adresse à appeler">
            <h2 class="text-sm font-semibold">Adresse à appeler</h2>
            <p class="text-sm text-muted-foreground">
                Appelez cette adresse à la fin de chaque exécution de votre tâche. Sans signal dans le délai prévu, vous
                êtes prévenu.
            </p>
            <CodeBlock :code="heartbeatUrl" />
            <p class="text-sm text-muted-foreground">
                Par exemple, à la fin d'une ligne cron, après la commande de votre tâche :
            </p>
            <CodeBlock :code="`curl -fsS ${heartbeatUrl}`" />
        </section>
        <p v-if="monitor.type === 'heartbeat'" class="text-sm text-muted-foreground">
            <template v-if="monitor.lastHeartbeatAt">Dernier signal reçu : {{ at(monitor.lastHeartbeatAt) }}</template>
            <template v-else>Aucun signal reçu pour le moment</template>
        </p>

        <Alert v-if="confirmingDeletion" class="border-destructive/40">
            <TriangleAlert />
            <AlertDescription class="space-y-3">
                <p>La suppression est définitive : elle supprime aussi tout l'historique de ce moniteur.</p>
                <div class="flex flex-wrap items-center gap-3">
                    <Button variant="destructive" @click="destroy">Confirmer la suppression</Button>
                    <Button variant="ghost" @click="confirmingDeletion = false">Annuler</Button>
                </div>
            </AlertDescription>
        </Alert>

        <div v-if="test.phase !== 'idle'" class="space-y-2 rounded-xl border px-4 py-3 text-sm" role="status">
            <p class="text-xs text-muted-foreground">Test manuel : n'affecte ni l'état ni les statistiques.</p>
            <p v-if="test.phase === 'running'" class="flex items-center gap-2">
                <LoaderCircle class="size-4 animate-spin" aria-hidden="true" />
                {{ test.result?.status === 'running' ? 'Test en cours…' : 'Test en attente…' }}
            </p>
            <p v-else-if="test.phase === 'failed'" class="text-destructive">{{ test.message }}</p>
            <template v-else>
                <p v-if="test.result.status === 'skipped'" class="text-muted-foreground">
                    Le test a été ignoré.
                    <template v-if="test.result.detail">{{ test.result.detail }}</template>
                </p>
                <div v-else class="space-y-1">
                    <p class="font-medium" :class="outcomeLabels[test.result.outcome ?? 'unknown']?.class">
                        {{ outcomeLabels[test.result.outcome ?? 'unknown']?.label }}
                        <span class="font-normal text-muted-foreground">
                            <template v-if="test.result.statusCode !== null"
                                >· HTTP {{ test.result.statusCode }}</template
                            >
                            <template v-if="test.result.latencyMs !== null">
                                · {{ formatLatency(test.result.latencyMs) }}
                            </template>
                            <template v-if="test.result.finishedAt !== null">
                                · {{ at(test.result.finishedAt) }}
                            </template>
                        </span>
                    </p>
                    <p v-if="test.result.error" class="text-destructive">{{ test.result.error }}</p>
                    <p v-if="test.result.detail" class="text-muted-foreground">{{ test.result.detail }}</p>
                </div>
            </template>
        </div>
    </header>

    <section class="space-y-3" aria-label="Historique sur 90 jours">
        <h2 class="text-sm font-semibold">90 derniers jours</h2>
        <div v-if="timeline.length" class="rounded-xl border p-4">
            <ul class="flex h-9 gap-px">
                <li
                    v-for="day in timeline"
                    :key="day.day"
                    :title="dayTitle(day)"
                    :class="['min-w-0 flex-1 rounded-xs', dayColors[day.status]]"
                >
                    <span class="sr-only">{{ dayTitle(day) }}</span>
                </li>
            </ul>
            <div class="mt-3 flex flex-wrap items-center gap-4 text-xs text-muted-foreground">
                <span v-for="(label, status) in dayLabels" :key="status" class="flex items-center gap-1.5">
                    <span :class="['size-2.5 rounded-xs', dayColors[status]]" aria-hidden="true" />{{ label }}
                </span>
            </div>
        </div>
        <EmptyState v-else title="Aucun historique pour le moment" />
    </section>

    <section class="space-y-3" aria-label="Indicateurs">
        <div class="flex flex-wrap items-center justify-between gap-3">
            <h2 class="text-sm font-semibold">Indicateurs</h2>
            <div class="flex gap-1" role="group" aria-label="Période">
                <Button
                    v-for="item in ranges"
                    :key="item.key"
                    size="sm"
                    :variant="range === item.key ? 'default' : 'outline'"
                    :aria-pressed="range === item.key"
                    @click="selectRange(item.key)"
                >
                    {{ item.label }}
                </Button>
            </div>
        </div>

        <div class="overflow-hidden rounded-xl border bg-card">
            <div class="grid grid-cols-2 gap-px bg-border lg:grid-cols-4">
                <StatCard label="Disponibilité" :value="formatAvailability(stats.availability)" />
                <StatCard label="Temps de réponse moyen" :value="formatLatency(latencyStats?.average_ms ?? null)" />
                <StatCard label="Incidents" :value="formatNumber(stats.incidents)" />
                <StatCard
                    label="Durée de panne"
                    :value="stats.downtime_ms ? formatLongDuration(stats.downtime_ms) : 'Aucune'"
                />
            </div>
        </div>

        <button
            type="button"
            class="flex items-center gap-1.5 text-sm text-muted-foreground hover:text-foreground"
            :aria-expanded="detailsOpen"
            aria-controls="monitor-stats-details"
            @click="detailsOpen = !detailsOpen"
        >
            <ChevronDown class="size-4 transition-transform" :class="detailsOpen ? undefined : '-rotate-90'" />
            Détails
        </button>

        <div v-show="detailsOpen" id="monitor-stats-details" class="space-y-3">
            <div class="overflow-hidden rounded-xl border bg-card">
                <div class="grid grid-cols-2 gap-px bg-border lg:grid-cols-4">
                    <StatCard
                        label="Disponibilité hors maintenance"
                        :value="formatAvailability(stats.availability_outside_maintenance)"
                    />
                    <StatCard
                        label="Durée de panne hors maintenance"
                        :value="formatLongDuration(stats.downtime_outside_maintenance_ms)"
                    />
                    <StatCard
                        label="Temps de réponse min / max"
                        :value="
                            latencyStats
                                ? `${formatLatency(latencyStats.min_ms)} / ${formatLatency(latencyStats.max_ms)}`
                                : '-'
                        "
                    />
                    <StatCard label="Part de la période mesurée" :value="formatAvailability(stats.coverage)" />
                    <StatCard label="Médiane (P50)" :value="formatLatency(latencyStats?.p50_ms ?? null)" />
                    <StatCard label="P95" :value="formatLatency(latencyStats?.p95_ms ?? null)" />
                    <StatCard label="P99" :value="formatLatency(latencyStats?.p99_ms ?? null)" />
                    <StatCard label="Mesures" :value="formatNumber(latencyStats?.count ?? 0)" />
                </div>
            </div>
            <p class="text-xs text-muted-foreground">
                {{ formatNumber(stats.observed_checks) }} vérifications observées, dont
                {{ formatNumber(stats.valid_checks) }} valides, pour {{ formatNumber(stats.expected_checks) }} attendues
                sur la période.
            </p>
        </div>
    </section>

    <section class="space-y-3" aria-label="Incidents">
        <h2 class="text-sm font-semibold">Incidents</h2>
        <EmptyState v-if="!incidents.length" title="Aucun incident sur la période" />
        <div v-else class="overflow-x-auto rounded-xl border">
            <Table>
                <TableHeader>
                    <TableRow>
                        <TableHead class="pl-4">Début</TableHead>
                        <TableHead>Fin</TableHead>
                        <TableHead>Durée</TableHead>
                        <TableHead>Cause</TableHead>
                        <TableHead class="text-right">Tentatives</TableHead>
                        <TableHead class="pr-4"><span class="sr-only">Impact</span></TableHead>
                    </TableRow>
                </TableHeader>
                <TableBody>
                    <TableRow v-for="incident in incidents" :key="incident.id">
                        <TableCell class="pl-4 text-xs">
                            {{ at(incident.firstFailureAt) }}
                            <Badge v-if="incident.imported" variant="outline" class="ml-1">Importé</Badge>
                        </TableCell>
                        <TableCell class="text-xs">
                            {{ incident.endedAt === null ? 'En cours' : at(incident.endedAt) }}
                        </TableCell>
                        <TableCell class="tabular-nums">{{ formatLongDuration(incident.durationMs) }}</TableCell>
                        <TableCell class="max-w-64 truncate text-xs text-muted-foreground">
                            <template v-if="incident.statusCode !== null">HTTP {{ incident.statusCode }} · </template>
                            {{ incident.error ?? incident.detail ?? '-' }}
                        </TableCell>
                        <TableCell class="text-right tabular-nums">{{ incident.attempts }}</TableCell>
                        <TableCell class="pr-4 text-right">
                            <Button variant="ghost" size="sm" as-child>
                                <Link :href="`/monitors/${monitor.id}/incidents/${incident.id}/impact`">Impact</Link>
                            </Button>
                        </TableCell>
                    </TableRow>
                </TableBody>
            </Table>
        </div>
    </section>

    <section
        v-if="monitor.type !== 'heartbeat' && (certificate || domain)"
        class="space-y-3"
        aria-label="Domaine et certificat"
    >
        <div class="flex flex-wrap items-center gap-x-8 gap-y-1 rounded-xl border px-4 py-3 text-sm">
            <p v-if="certificate">
                <span class="text-muted-foreground">Certificat SSL :</span>
                <span :class="['ml-1 font-medium', certificateStates[certificate.state].class]">
                    {{ certificateStates[certificate.state].label }}
                </span>
                <span v-if="certificate.expiresAt" class="text-muted-foreground">
                    ({{ remaining(certificate.expiresAt) }})
                </span>
            </p>
            <p v-if="domain">
                <span class="text-muted-foreground">Nom de domaine :</span>
                <template v-if="domainPending"> vérification en cours</template>
                <template v-else>
                    <span :class="['ml-1 font-medium', (domainStates[domain.state] ?? domainStates.unknown)?.class]">
                        {{ domainStates[domain.state]?.label ?? domain.state }}
                    </span>
                    <span v-if="domain.expiresAt" class="text-muted-foreground">
                        ({{ remaining(domain.expiresAt) }})
                    </span>
                </template>
            </p>
            <button
                type="button"
                class="ml-auto flex items-center gap-1.5 text-muted-foreground hover:text-foreground"
                :aria-expanded="expiryOpen"
                aria-controls="monitor-expiry-details"
                @click="expiryOpen = !expiryOpen"
            >
                <ChevronDown class="size-4 transition-transform" :class="expiryOpen ? undefined : '-rotate-90'" />
                Détails
            </button>
        </div>
        <div v-show="expiryOpen" id="monitor-expiry-details" class="grid gap-4 md:grid-cols-2">
            <div class="space-y-2 rounded-xl border p-4">
                <h2 class="text-sm font-semibold">Certificat SSL</h2>
                <template v-if="certificate">
                    <p :class="['text-sm font-medium', certificateStates[certificate.state].class]">
                        {{ certificateStates[certificate.state].label }}
                    </p>
                    <p class="text-sm text-muted-foreground">Expiration : {{ expiry(certificate.expiresAt) }}</p>
                    <p class="text-xs text-muted-foreground">Vérifié le {{ at(certificate.checkedAt) }}</p>
                </template>
                <p v-else class="text-sm text-muted-foreground">Aucune information sur le certificat.</p>
            </div>
            <div class="space-y-2 rounded-xl border p-4">
                <h2 class="text-sm font-semibold">Nom de domaine</h2>
                <template v-if="domain && domainPending">
                    <p class="text-sm">{{ domain.domain }}</p>
                    <p class="text-sm text-muted-foreground">
                        Première vérification auprès du registre en cours, le résultat s'affiche dans un instant.
                    </p>
                </template>
                <template v-else-if="domain">
                    <p class="text-sm">{{ domain.domain }}</p>
                    <p :class="['text-sm font-medium', (domainStates[domain.state] ?? domainStates.unknown)?.class]">
                        {{ domainStates[domain.state]?.label ?? domain.state }}
                    </p>
                    <p class="text-sm text-muted-foreground">Expiration : {{ expiry(domain.expiresAt) }}</p>
                    <p v-if="domain.source" class="text-xs text-muted-foreground">Source : {{ domain.source }}</p>
                    <p class="text-xs text-muted-foreground">
                        Vérifié le {{ at(domain.checkedAt) }}
                        <template v-if="domain.lastReliableAt"
                            >· dernière donnée fiable le {{ at(domain.lastReliableAt) }}</template
                        >
                    </p>
                    <p v-if="domain.error" class="text-xs text-destructive">{{ domain.error }}</p>
                </template>
                <p v-else class="text-sm text-muted-foreground">La surveillance du domaine n'est pas activée.</p>
            </div>
        </div>
    </section>

    <section v-if="monitor.type !== 'heartbeat'" class="space-y-3" aria-label="Temps de réponse">
        <h2 class="text-sm font-semibold">Temps de réponse</h2>
        <div class="rounded-xl border px-3 pt-5 pb-3 sm:px-5">
            <MonitorLatencyChart
                v-if="latency.length > 1"
                :points="latency"
                :real-user-points="realUserLatency ?? []"
            />
            <p v-else class="py-8 text-center text-sm text-muted-foreground">Pas assez de mesures sur la période.</p>
        </div>
    </section>

    <section class="space-y-3" aria-label="Vérifications">
        <h2 class="text-sm font-semibold">Dernières vérifications</h2>
        <EmptyState v-if="!loadedChecks.length" title="Aucune vérification pour le moment" />
        <template v-else>
            <div class="overflow-x-auto rounded-xl border">
                <Table>
                    <TableHeader>
                        <TableRow>
                            <TableHead class="pl-4">Date</TableHead>
                            <TableHead>Type</TableHead>
                            <TableHead>Résultat</TableHead>
                            <TableHead>Statut</TableHead>
                            <TableHead class="text-right">Temps de réponse</TableHead>
                            <TableHead class="pr-4">Détail</TableHead>
                        </TableRow>
                    </TableHeader>
                    <TableBody>
                        <TableRow v-for="check in loadedChecks" :key="check.id">
                            <TableCell class="pl-4 text-xs whitespace-nowrap">{{ at(check.checkedAt) }}</TableCell>
                            <TableCell class="text-xs">
                                {{ kindLabels[check.kind] }}
                                <Badge v-if="check.origin === 'imported'" variant="outline" class="ml-1">Importé</Badge>
                                <Badge v-if="check.inMaintenance" variant="outline" class="ml-1">Maintenance</Badge>
                            </TableCell>
                            <TableCell :class="['text-sm font-medium', outcomeLabels[check.outcome]?.class]">
                                {{ outcomeLabels[check.outcome]?.label ?? check.outcome }}
                            </TableCell>
                            <TableCell class="tabular-nums">{{ check.statusCode ?? '-' }}</TableCell>
                            <TableCell class="text-right tabular-nums">{{ formatLatency(check.latencyMs) }}</TableCell>
                            <TableCell class="max-w-72 truncate pr-4 text-xs text-muted-foreground">
                                {{ check.error ?? check.detail ?? check.dnsRecords?.join(', ') ?? '' }}
                            </TableCell>
                        </TableRow>
                    </TableBody>
                </Table>
            </div>
            <div class="flex items-center gap-3">
                <Button v-if="hasMoreChecks" variant="outline" :disabled="loadingChecks" @click="loadMoreChecks">
                    Charger plus
                </Button>
                <p v-if="checksFailed" class="text-sm text-destructive">Impossible de charger les vérifications.</p>
            </div>
        </template>
    </section>

    <section v-if="notifications.length" class="space-y-3" aria-label="Notifications">
        <h2 class="text-sm font-semibold">Notifications</h2>
        <div class="overflow-x-auto rounded-xl border">
            <Table>
                <TableHeader>
                    <TableRow>
                        <TableHead class="pl-4">Date</TableHead>
                        <TableHead>Événement</TableHead>
                        <TableHead>Canal</TableHead>
                        <TableHead>Statut</TableHead>
                        <TableHead class="pr-4">Détail</TableHead>
                    </TableRow>
                </TableHeader>
                <TableBody>
                    <TableRow v-for="notification in notifications" :key="notification.id">
                        <TableCell class="pl-4 text-xs whitespace-nowrap">
                            {{ at(notification.sentAt ?? notification.createdAt) }}
                        </TableCell>
                        <TableCell>{{ notification.event }}</TableCell>
                        <TableCell>{{ notification.channel }}</TableCell>
                        <TableCell :class="notification.status === 'failed' ? 'text-destructive' : undefined">
                            {{ notificationStatuses[notification.status] }}
                            <span v-if="notification.attempts > 1" class="text-xs text-muted-foreground">
                                ({{ notification.attempts }} essais)
                            </span>
                        </TableCell>
                        <TableCell class="max-w-64 truncate pr-4 text-xs text-muted-foreground">
                            {{ notification.error ?? '' }}
                        </TableCell>
                    </TableRow>
                </TableBody>
            </Table>
        </div>
    </section>
</template>
