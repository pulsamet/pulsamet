<script setup lang="ts">
import CodeBlock from '@/components/CodeBlock.vue';
import EmptyState from '@/components/EmptyState.vue';
import MonitorStateBadge from '@/components/MonitorStateBadge.vue';
import StatCard from '@/components/StatCard.vue';
import SettingsSection from '@/components/SettingsSection.vue';
import { Alert, AlertDescription } from '@/components/ui/alert';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { NativeSelect, NativeSelectOption } from '@/components/ui/native-select';
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/table';
import AppLayout from '@/layouts/AppLayout.vue';
import { formatNumber } from '@/lib/format';
import { formatAvailability, formatInstant, formatLatency, stateMeta, typeLabels } from '@/lib/monitoring';
import type { DisplayState, MonitorSummary } from '@/types/monitoring';
import { Form, Link, router, usePoll } from '@inertiajs/vue3';
import { Pause, Play, Plus, TriangleAlert } from '@lucide/vue';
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

const count = (state: DisplayState) => props.monitors.filter((monitor) => monitor.displayState === state).length;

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

function toggle(monitor: MonitorSummary) {
    const url = `/monitors/${monitor.id}/pause`;

    if (monitor.enabled) {
        router.post(url, {}, { preserveScroll: true });
    } else {
        router.delete(url, { preserveScroll: true });
    }
}
</script>

<template>
    <header class="flex items-center justify-between gap-4">
        <div>
            <h1 class="text-xl font-semibold tracking-tight">Monitoring</h1>
            <p class="text-sm text-muted-foreground">Surveillez la disponibilité de vos sites et services.</p>
        </div>
        <Button v-if="canCreate && monitors.length" as-child>
            <Link href="/monitors/create"><Plus /> Créer un moniteur</Link>
        </Button>
    </header>

    <EmptyState
        v-if="!monitors.length"
        title="Aucun moniteur pour le moment"
        :description="
            canCreate
                ? 'Créez votre premier moniteur pour surveiller la disponibilité d\'un site ou d\'un service.'
                : 'Aucun moniteur n\'est accessible pour l\'instant.'
        "
    >
        <Button v-if="canCreate" as-child>
            <Link href="/monitors/create"><Plus /> Créer un moniteur</Link>
        </Button>
    </EmptyState>

    <template v-else>
        <section class="overflow-hidden rounded-xl border bg-card" aria-label="Synthèse">
            <div class="grid grid-cols-2 gap-px bg-border lg:grid-cols-5">
                <StatCard label="Moniteurs actifs" :value="formatNumber(monitors.filter((m) => m.enabled).length)" />
                <StatCard label="Opérationnels" :value="formatNumber(count('up'))" />
                <StatCard label="En panne" :value="formatNumber(count('down'))" />
                <StatCard label="Inconnus" :value="formatNumber(count('unknown'))" />
                <StatCard label="Incidents ouverts" :value="formatNumber(openIncidents)" />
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
        </div>

        <EmptyState v-if="!filtered.length" title="Aucun moniteur ne correspond à ces filtres" />

        <div v-else class="overflow-x-auto rounded-xl border">
            <Table>
                <TableHeader>
                    <TableRow>
                        <TableHead class="pl-4">Nom</TableHead>
                        <TableHead>Type</TableHead>
                        <TableHead>Cible</TableHead>
                        <TableHead>État</TableHead>
                        <TableHead class="text-right">24 h</TableHead>
                        <TableHead class="text-right">30 j</TableHead>
                        <TableHead class="text-right">Temps de réponse</TableHead>
                        <TableHead>Dernière vérification</TableHead>
                        <TableHead>Prochaine vérification</TableHead>
                        <TableHead class="pr-4"><span class="sr-only">Actions</span></TableHead>
                    </TableRow>
                </TableHeader>
                <TableBody>
                    <TableRow v-for="monitor in filtered" :key="monitor.id">
                        <TableCell class="pl-4 font-medium">
                            <Link :href="`/monitors/${monitor.id}`" class="hover:underline">{{ monitor.name }}</Link>
                        </TableCell>
                        <TableCell>{{ typeLabels[monitor.type] }}</TableCell>
                        <TableCell class="max-w-56 truncate font-mono text-xs text-muted-foreground">
                            {{ monitor.target }}
                        </TableCell>
                        <TableCell><MonitorStateBadge :state="monitor.displayState" /></TableCell>
                        <TableCell
                            :class="[
                                'text-right tabular-nums',
                                monitor.availability24h === null && 'text-xs text-muted-foreground',
                            ]"
                        >
                            {{ formatAvailability(monitor.availability24h) }}
                        </TableCell>
                        <TableCell
                            :class="[
                                'text-right tabular-nums',
                                monitor.availability30d === null && 'text-xs text-muted-foreground',
                            ]"
                        >
                            {{ formatAvailability(monitor.availability30d) }}
                        </TableCell>
                        <TableCell class="text-right tabular-nums">{{
                            formatLatency(monitor.lastLatencyMs)
                        }}</TableCell>
                        <TableCell class="text-xs text-muted-foreground">
                            {{ formatInstant(monitor.lastCheckAt) }}
                        </TableCell>
                        <TableCell class="text-xs text-muted-foreground">
                            {{ monitor.enabled ? formatInstant(monitor.nextCheckAt) : '-' }}
                        </TableCell>
                        <TableCell class="pr-4 text-right">
                            <Button
                                v-if="siteManageable(monitor)"
                                variant="ghost"
                                size="icon-sm"
                                :aria-label="monitor.enabled ? 'Mettre en pause' : 'Reprendre'"
                                @click="toggle(monitor)"
                            >
                                <Pause v-if="monitor.enabled" />
                                <Play v-else />
                            </Button>
                        </TableCell>
                    </TableRow>
                </TableBody>
            </Table>
        </div>
    </template>

    <SettingsSection
        v-if="isAdmin"
        title="Accès API"
        description="Lisez vos moniteurs depuis un script ou un outil externe."
        class="mt-4"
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
