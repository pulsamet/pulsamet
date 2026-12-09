<script setup lang="ts">
import CodeBlock from '@/components/CodeBlock.vue';
import EmptyState from '@/components/EmptyState.vue';
import MonitorDayStrip from '@/components/MonitorDayStrip.vue';
import MonitorStateBadge from '@/components/MonitorStateBadge.vue';
import SettingsSection from '@/components/SettingsSection.vue';
import { Alert, AlertDescription } from '@/components/ui/alert';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { NativeSelect, NativeSelectOption } from '@/components/ui/native-select';
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/table';
import AppLayout from '@/layouts/AppLayout.vue';
import { formatNumber } from '@/lib/format';
import {
    formatAvailability,
    formatInstant,
    insufficientData,
    formatLatency,
    stateMeta,
    typeLabels,
} from '@/lib/monitoring';
import type { DisplayState, MonitorSummary } from '@/types/monitoring';
import { Form, Link, router, usePoll } from '@inertiajs/vue3';
import { CalendarClock, ChevronDown, Pause, Play, Plus, TriangleAlert } from '@lucide/vue';
import { computed, ref } from 'vue';

defineOptions({ layout: AppLayout });

const props = defineProps<{
    monitors: MonitorSummary[];
    sites: { id: number; name: string; canManage: boolean }[];
    openIncidents: number;
    canCreate: boolean;
    isAdmin: boolean;
    apiToken: { hint: string } | null;
    newApiToken: string | null;
}>();

usePoll(30_000, { only: ['monitors', 'openIncidents'] });

const apiExample = `curl -H "Authorization: Bearer <jeton>" https://votre-domaine/api/v1/monitors`;
const confirmingTokenAction = ref<'regenerate' | 'revoke' | null>(null);

const search = ref('');
const stateFilter = ref<DisplayState | ''>('');
const siteFilter = ref('');

function plural(count: number, word: string): string {
    return `${formatNumber(count)} ${word}${count > 1 ? 's' : ''}`;
}

const count = (state: DisplayState) => props.monitors.filter((monitor) => monitor.displayState === state).length;
const watched = computed(() => props.monitors.length - count('paused'));

const overview = computed(() => {
    const down = count('down');

    if (down > 0) {
        return { tone: 'text-destructive', dot: 'bg-destructive', title: `${plural(down, 'moniteur')} en panne` };
    }
    if (watched.value === 0) {
        return { tone: 'text-muted-foreground', dot: 'bg-muted-foreground', title: 'Tous les moniteurs sont en pause' };
    }
    if (count('up') + count('maintenance') === watched.value) {
        return { tone: 'text-success', dot: 'bg-success', title: 'Tout fonctionne' };
    }

    return { tone: 'text-foreground', dot: 'bg-chart-3', title: 'Vérifications en cours' };
});

const overviewDetail = computed(() => {
    const paused = count('paused');
    const parts = [`${plural(watched.value, 'moniteur')} ${watched.value > 1 ? 'surveillés' : 'surveillé'}`];

    if (paused > 0) {
        parts.push(`${formatNumber(paused)} en pause`);
    }
    if (props.openIncidents > 0) {
        parts.push(`${plural(props.openIncidents, 'incident')} en cours`);
    }

    return parts.join(', ');
});

const filtered = computed(() => {
    const term = search.value.trim().toLowerCase();

    return props.monitors.filter(
        (monitor) =>
            (stateFilter.value === '' || monitor.displayState === stateFilter.value) &&
            (siteFilter.value === '' || String(monitor.siteId) === siteFilter.value) &&
            (term === '' || `${monitor.name} ${monitor.target}`.toLowerCase().includes(term)),
    );
});

const siteManageable = (monitor: MonitorSummary) =>
    props.isAdmin || props.sites.some((site) => site.id === monitor.siteId && site.canManage);

const pauseMenu = ref<{ id: MonitorSummary['id']; top: string; right: string } | null>(null);

// Le tableau rogne ce qui dépasse de son cadre : le menu se place donc par rapport à la fenêtre.
function togglePauseMenu(monitor: MonitorSummary, event: MouseEvent) {
    if (pauseMenu.value?.id === monitor.id) {
        pauseMenu.value = null;
        return;
    }

    const button = (event.currentTarget as HTMLElement).getBoundingClientRect();

    pauseMenu.value = {
        id: monitor.id,
        top: `${button.bottom + 4}px`,
        right: `${window.innerWidth - button.right}px`,
    };
}
const pauseDurations = [
    { label: '30 minutes', minutes: 30 },
    { label: '1 heure', minutes: 60 },
    { label: '4 heures', minutes: 240 },
    { label: '24 heures', minutes: 1440 },
    { label: "Jusqu'à la reprise manuelle", minutes: null },
];

function pause(monitor: MonitorSummary, minutes: number | null) {
    pauseMenu.value = null;
    router.post(`/monitors/${monitor.id}/pause`, { minutes }, { preserveScroll: true });
}

function resume(monitor: MonitorSummary) {
    router.delete(`/monitors/${monitor.id}/pause`, { preserveScroll: true });
}

const selectedSite = computed(() => props.sites.find((site) => String(site.id) === siteFilter.value) ?? null);
const siteMonitors = computed(() => props.monitors.filter((monitor) => String(monitor.siteId) === siteFilter.value));
const canBulkManage = computed(
    () =>
        selectedSite.value !== null && (props.isAdmin || selectedSite.value.canManage) && siteMonitors.value.length > 0,
);
const hasTimedPause = computed(() => siteMonitors.value.some((monitor) => !monitor.enabled && monitor.pausedUntil));
const siteMenuOpen = ref(false);
const sitePauseDurations = pauseDurations.filter((duration) => duration.minutes !== null);

function pauseSite(minutes: number) {
    siteMenuOpen.value = false;
    router.post(`/sites/${siteFilter.value}/monitor-pause`, { minutes }, { preserveScroll: true });
}

function resumeSite() {
    siteMenuOpen.value = false;
    router.delete(`/sites/${siteFilter.value}/monitor-pause`, { preserveScroll: true });
}

const apiOpen = ref(props.newApiToken !== null);

const firstSteps = [
    {
        title: 'Ajoutez une adresse à surveiller',
        description: "Collez l'adresse de votre site : le reste est déjà réglé.",
        href: '/monitors/create',
        action: 'Créer un moniteur',
    },
    {
        title: 'Choisissez où recevoir les alertes',
        description: 'E-mail, Discord, Telegram, Slack ou webhook.',
        href: '/monitor-channels',
        action: 'Ajouter un canal',
    },
    {
        title: 'Envoyez une alerte de test',
        description: 'Le bouton Tester de chaque canal vérifie que le message arrive bien.',
        href: '/monitor-channels',
        action: 'Tester un canal',
    },
];
</script>

<template>
    <header class="flex flex-wrap items-center justify-between gap-4">
        <div>
            <h1 class="text-xl font-semibold tracking-tight">Monitoring</h1>
            <p class="text-sm text-muted-foreground">Surveillez la disponibilité de vos sites et services.</p>
        </div>
        <div class="flex flex-wrap items-center gap-2">
            <Button v-if="isAdmin" as-child variant="ghost">
                <Link href="/monitor-imports">Importer depuis Uptime Kuma</Link>
            </Button>
            <Button v-if="canCreate && monitors.length" as-child>
                <Link href="/monitors/create"><Plus /> Créer un moniteur</Link>
            </Button>
        </div>
    </header>

    <EmptyState
        v-if="!monitors.length && !canCreate"
        title="Aucun moniteur pour le moment"
        description="Aucun moniteur n'est accessible pour l'instant."
    />

    <section v-else-if="!monitors.length" class="rounded-xl border" aria-label="Premiers pas">
        <div class="border-b px-5 py-4">
            <h2 class="font-medium">Soyez prévenu quand votre site tombe</h2>
            <p class="text-sm text-muted-foreground">Trois étapes, quelques minutes.</p>
        </div>
        <ol class="divide-y">
            <li
                v-for="(step, index) in firstSteps"
                :key="step.title"
                class="flex flex-wrap items-center gap-4 px-5 py-4"
            >
                <span
                    class="flex size-7 shrink-0 items-center justify-center rounded-full bg-muted text-sm font-medium tabular-nums"
                >
                    {{ index + 1 }}
                </span>
                <div class="min-w-0 flex-1">
                    <p class="text-sm font-medium">{{ step.title }}</p>
                    <p class="text-sm text-muted-foreground">{{ step.description }}</p>
                </div>
                <Button v-if="index === 0 || isAdmin" as-child :variant="index === 0 ? 'default' : 'outline'" size="sm">
                    <Link :href="step.href">{{ step.action }}</Link>
                </Button>
            </li>
        </ol>
    </section>

    <template v-else>
        <section class="flex items-center gap-3" aria-label="Synthèse">
            <span class="size-2.5 shrink-0 rounded-full" :class="overview.dot" aria-hidden="true" />
            <div>
                <p class="text-lg font-semibold tracking-tight" :class="overview.tone">{{ overview.title }}</p>
                <p class="text-sm text-muted-foreground">{{ overviewDetail }}</p>
            </div>
        </section>

        <div class="flex flex-wrap items-center gap-2">
            <label class="sr-only" for="monitor-search">Rechercher</label>
            <Input
                id="monitor-search"
                v-model="search"
                type="search"
                placeholder="Rechercher un moniteur"
                class="w-64"
            />
            <label class="sr-only" for="monitor-state">État</label>
            <NativeSelect id="monitor-state" v-model="stateFilter" class="w-auto min-w-40">
                <NativeSelectOption value="">Tous les états</NativeSelectOption>
                <NativeSelectOption v-for="(meta, state) in stateMeta" :key="state" :value="state">
                    {{ meta.label }}
                </NativeSelectOption>
            </NativeSelect>
            <template v-if="sites.length">
                <label class="sr-only" for="monitor-site">Site</label>
                <NativeSelect id="monitor-site" v-model="siteFilter" class="w-auto min-w-40">
                    <NativeSelectOption value="">Tous les sites</NativeSelectOption>
                    <NativeSelectOption v-for="site in sites" :key="site.id" :value="String(site.id)">
                        {{ site.name }}
                    </NativeSelectOption>
                </NativeSelect>
            </template>
            <div v-if="canBulkManage" class="relative">
                <Button
                    type="button"
                    variant="outline"
                    aria-haspopup="menu"
                    :aria-expanded="siteMenuOpen"
                    @click="siteMenuOpen = !siteMenuOpen"
                >
                    Tout le site <ChevronDown />
                </Button>
                <template v-if="siteMenuOpen">
                    <button
                        type="button"
                        class="fixed inset-0 z-10 cursor-default"
                        aria-label="Fermer le menu"
                        @click="siteMenuOpen = false"
                    />
                    <div
                        class="absolute right-0 z-20 mt-1 w-56 rounded-lg border bg-popover p-1 text-left text-popover-foreground shadow-md"
                        role="menu"
                        aria-label="Actions sur tout le site"
                    >
                        <p class="px-2 py-1.5 text-xs text-muted-foreground">Mettre en pause pendant</p>
                        <button
                            v-for="duration in sitePauseDurations"
                            :key="duration.label"
                            type="button"
                            role="menuitem"
                            class="block w-full rounded-md px-2 py-1.5 text-left text-sm hover:bg-muted"
                            @click="pauseSite(duration.minutes!)"
                        >
                            {{ duration.label }}
                        </button>
                        <template v-if="hasTimedPause">
                            <hr class="my-1" />
                            <button
                                type="button"
                                role="menuitem"
                                class="block w-full rounded-md px-2 py-1.5 text-left text-sm hover:bg-muted"
                                @click="resumeSite"
                            >
                                Reprendre
                            </button>
                        </template>
                        <template v-if="isAdmin">
                            <hr class="my-1" />
                            <Link
                                :href="`/maintenance-windows?site=${siteFilter}`"
                                role="menuitem"
                                class="flex w-full items-center gap-2 rounded-md px-2 py-1.5 text-left text-sm hover:bg-muted"
                            >
                                <CalendarClock class="size-4" /> Planifier une maintenance
                            </Link>
                        </template>
                    </div>
                </template>
            </div>
        </div>

        <EmptyState v-if="!filtered.length" title="Aucun moniteur ne correspond à ces filtres" />

        <div v-else class="rounded-xl border">
            <Table>
                <TableHeader>
                    <TableRow>
                        <TableHead class="pl-4">État</TableHead>
                        <TableHead>Moniteur</TableHead>
                        <TableHead class="text-right">Disponibilité (30 j)</TableHead>
                        <TableHead class="text-right">Temps de réponse</TableHead>
                        <TableHead>Dernière vérification</TableHead>
                        <TableHead class="pr-4"><span class="sr-only">Actions</span></TableHead>
                    </TableRow>
                </TableHeader>
                <TableBody>
                    <TableRow v-for="monitor in filtered" :key="monitor.id">
                        <TableCell class="pl-4">
                            <MonitorStateBadge :state="monitor.displayState" />
                            <p v-if="monitor.pausedUntil" class="text-xs text-muted-foreground">
                                jusqu'au {{ formatInstant(monitor.pausedUntil) }}
                            </p>
                        </TableCell>
                        <TableCell :class="monitor.enabled ? undefined : 'opacity-60'">
                            <Link :href="`/monitors/${monitor.id}`" class="font-medium hover:underline">
                                {{ monitor.name }}
                            </Link>
                            <p class="max-w-72 truncate font-mono text-xs text-muted-foreground">
                                {{ typeLabels[monitor.type] }} {{ monitor.target }}
                            </p>
                        </TableCell>
                        <TableCell :class="monitor.enabled ? undefined : 'opacity-60'">
                            <div class="flex items-center justify-end gap-2">
                                <MonitorDayStrip :days="monitor.days" />
                                <span
                                    class="w-14 text-right text-xs tabular-nums"
                                    :class="monitor.availability30d === null && 'text-muted-foreground'"
                                    :title="monitor.availability30d === null ? insufficientData : undefined"
                                >
                                    {{
                                        monitor.availability30d === null
                                            ? '-'
                                            : formatAvailability(monitor.availability30d)
                                    }}
                                </span>
                            </div>
                        </TableCell>
                        <TableCell
                            class="text-right tabular-nums"
                            :class="monitor.enabled ? undefined : 'text-muted-foreground'"
                        >
                            {{ formatLatency(monitor.lastLatencyMs) }}
                        </TableCell>
                        <TableCell class="text-xs text-muted-foreground">
                            {{ formatInstant(monitor.lastCheckAt) }}
                        </TableCell>
                        <TableCell class="pr-4 text-right">
                            <template v-if="siteManageable(monitor)">
                                <Button
                                    v-if="monitor.enabled"
                                    variant="ghost"
                                    size="icon-sm"
                                    aria-label="Mettre en pause"
                                    aria-haspopup="menu"
                                    :aria-expanded="pauseMenu?.id === monitor.id"
                                    @click="togglePauseMenu(monitor, $event)"
                                >
                                    <Pause />
                                </Button>
                                <Button
                                    v-else
                                    variant="ghost"
                                    size="icon-sm"
                                    aria-label="Reprendre"
                                    @click="resume(monitor)"
                                >
                                    <Play />
                                </Button>
                                <template v-if="pauseMenu?.id === monitor.id">
                                    <button
                                        type="button"
                                        class="fixed inset-0 z-10 cursor-default"
                                        aria-label="Fermer le menu"
                                        @click="pauseMenu = null"
                                    />
                                    <div
                                        class="fixed z-20 w-56 rounded-lg border bg-popover p-1 text-left text-popover-foreground shadow-md"
                                        :style="{ top: pauseMenu.top, right: pauseMenu.right }"
                                        role="menu"
                                        aria-label="Durée de la pause"
                                    >
                                        <p class="px-2 py-1.5 text-xs text-muted-foreground">Mettre en pause pendant</p>
                                        <button
                                            v-for="duration in pauseDurations"
                                            :key="duration.label"
                                            type="button"
                                            role="menuitem"
                                            class="block w-full rounded-md px-2 py-1.5 text-left text-sm hover:bg-muted"
                                            @click="pause(monitor, duration.minutes)"
                                        >
                                            {{ duration.label }}
                                        </button>
                                    </div>
                                </template>
                            </template>
                        </TableCell>
                    </TableRow>
                </TableBody>
            </Table>
        </div>
    </template>

    <button
        type="button"
        class="mt-4 flex items-center gap-1.5 text-sm text-muted-foreground hover:text-foreground"
        :aria-expanded="apiOpen"
        aria-controls="monitoring-api"
        @click="apiOpen = !apiOpen"
    >
        <ChevronDown class="size-4 transition-transform" :class="apiOpen ? undefined : '-rotate-90'" />
        Accès API
    </button>

    <SettingsSection
        v-show="apiOpen"
        id="monitoring-api"
        title="Accès API"
        description="Lisez vos moniteurs depuis un script ou un outil externe."
    >
        <div class="space-y-4">
            <Alert v-if="newApiToken" class="border-chart-3/40">
                <TriangleAlert />
                <AlertDescription class="space-y-3">
                    <p class="font-medium text-foreground">Copiez-le maintenant : il ne sera plus affiché.</p>
                    <CodeBlock :code="newApiToken" />
                </AlertDescription>
            </Alert>

            <Form v-if="!apiToken" action="/api-token" method="post" #default="{ processing }">
                <Button type="submit" :disabled="processing">Générer un jeton</Button>
            </Form>

            <template v-else>
                <p class="font-mono text-sm">{{ apiToken.hint }}…</p>

                <div v-if="confirmingTokenAction === null" class="flex flex-wrap items-center gap-3">
                    <Button type="button" variant="outline" @click="confirmingTokenAction = 'regenerate'">
                        Régénérer
                    </Button>
                    <Button type="button" variant="destructive" @click="confirmingTokenAction = 'revoke'">
                        Révoquer
                    </Button>
                </div>
                <Form
                    v-else
                    action="/api-token"
                    :method="confirmingTokenAction === 'revoke' ? 'delete' : 'post'"
                    class="space-y-3"
                    #default="{ processing }"
                    @success="confirmingTokenAction = null"
                >
                    <p class="text-sm text-muted-foreground">
                        {{
                            confirmingTokenAction === 'revoke'
                                ? 'Le jeton sera révoqué et cessera de fonctionner immédiatement.'
                                : "L'ancien jeton cessera de fonctionner immédiatement."
                        }}
                    </p>
                    <div class="flex flex-wrap items-center gap-3">
                        <Button
                            type="submit"
                            :variant="confirmingTokenAction === 'revoke' ? 'destructive' : 'default'"
                            :disabled="processing"
                        >
                            {{
                                confirmingTokenAction === 'revoke'
                                    ? 'Confirmer la révocation'
                                    : 'Confirmer la régénération'
                            }}
                        </Button>
                        <Button type="button" variant="ghost" @click="confirmingTokenAction = null">Annuler</Button>
                    </div>
                </Form>
            </template>

            <div class="space-y-2">
                <p class="text-sm text-muted-foreground">
                    Envoyez l'en-tête <code class="font-mono">Authorization: Bearer &lt;jeton&gt;</code> sur
                    <code class="font-mono">/api/v1/monitors</code> :
                </p>
                <CodeBlock :code="apiExample" />
            </div>
        </div>
    </SettingsSection>
</template>
