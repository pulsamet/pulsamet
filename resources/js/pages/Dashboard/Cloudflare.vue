<script setup lang="ts">
import { Link, usePage } from '@inertiajs/vue3';
import { CircleHelp, Info, TriangleAlert } from '@lucide/vue';
import { computed, ref } from 'vue';
import CloudflareBreakdown from '@/components/CloudflareBreakdown.vue';
import DashboardHeader from '@/components/DashboardHeader.vue';
import EmptyState from '@/components/EmptyState.vue';
import SeriesChart from '@/components/SeriesChart.vue';
import StatCard from '@/components/StatCard.vue';
import StatsBoundary from '@/components/StatsBoundary.vue';
import { Alert, AlertDescription } from '@/components/ui/alert';
import { Button } from '@/components/ui/button';
import { Tabs, TabsList, TabsTrigger } from '@/components/ui/tabs';
import { Tooltip, TooltipContent, TooltipProvider, TooltipTrigger } from '@/components/ui/tooltip';
import AppLayout from '@/layouts/AppLayout.vue';
import {
    changeBetween,
    countryName,
    formatBucket,
    formatBytes,
    formatDateTime,
    formatNumber,
    formatPercent,
} from '@/lib/format';
import type { CloudflareMetric, CloudflareState, CloudflareStatus, SharedProps } from '@/types';
import type {
    CloudflareKpi,
    CloudflareStats,
    DashboardPeriod,
    DashboardSite,
    Maintenance,
    Outage,
    Unavailable,
} from '@/types/dashboard';

defineOptions({ layout: AppLayout });

const props = defineProps<{
    site: DashboardSite;
    period: DashboardPeriod;
    integration: CloudflareState | null;
    outages: Outage[];
    maintenance: Maintenance[];
    stats?: CloudflareStats | Unavailable | null;
}>();

const page = usePage<SharedProps>();
const canManage = computed(() => page.props.sites.find((site) => site.id === props.site.id)?.canManage ?? false);
const settingsUrl = computed(() => `/sites/${props.site.id}/edit`);

const statusLabels: Record<CloudflareStatus, string> = {
    synchronisation: 'Import en cours',
    actif: 'Actif',
    en_retard: 'En retard',
    a_reconnecter: 'À reconnecter',
    deconnecte: 'Déconnecté',
};

const lastSync = computed(() =>
    props.integration?.lastSuccessAt
        ? formatDateTime(Date.parse(props.integration.lastSuccessAt), props.site.timezone)
        : null,
);

function availability(metric: CloudflareMetric['metric']): CloudflareMetric['availability'] {
    return props.integration?.metrics.find((item) => item.metric === metric)?.availability ?? 'available';
}

const unavailable = (metric: CloudflareMetric['metric']) => availability(metric) === 'unavailable';

function value(kpi: CloudflareKpi, metric: CloudflareMetric['metric'], format = formatNumber): string {
    if (unavailable(metric)) {
        return 'Indisponible';
    }

    return kpi.value === null ? '-' : format(kpi.value);
}

function change(kpi: CloudflareKpi): number | null | undefined {
    return kpi.value === null || kpi.previous === null ? undefined : changeBetween(kpi.value, kpi.previous);
}

const cacheLabels: Record<string, string> = {
    hit: 'Servi depuis le cache (hit)',
    miss: 'Absent du cache (miss)',
    expired: 'Expiré (expired)',
    revalidated: 'Revalidé (revalidated)',
    stale: 'Périmé servi (stale)',
    updating: 'Mise à jour en cours (updating)',
    dynamic: 'Contenu dynamique (dynamic)',
    bypass: 'Cache contourné (bypass)',
    ignored: 'Ignoré (ignored)',
    deferred: 'Différé (deferred)',
    none: 'Répondu sans le cache (none)',
    unknown: 'Statut inconnu (unknown)',
};

const codeLabels: Record<string, string> = {
    '520': 'Réponse inattendue du serveur d’origine',
    '521': 'Serveur d’origine injoignable',
    '522': 'Délai de connexion dépassé',
    '523': 'Serveur d’origine inaccessible',
    '524': 'Délai de réponse dépassé',
    '525': 'Échec de la négociation TLS',
    '526': 'Certificat TLS invalide',
    '527': 'Erreur de connexion avec l’origine',
};

const actionLabels: Record<string, string> = {
    block: 'Bloqué (block)',
    challenge: 'Défi (challenge)',
    managed_challenge: 'Défi géré (managed_challenge)',
    js_challenge: 'Défi JavaScript (js_challenge)',
    log: 'Journalisé (log)',
    allow: 'Autorisé (allow)',
    skip: 'Ignoré (skip)',
    unknown: 'Action inconnue',
};

const chartMetric = ref<'requests' | 'visits'>('requests');

const points = (data: CloudflareStats) =>
    data.series.map((point) => ({
        bucket: point.bucket,
        label: formatBucket(point.bucket, props.period.interval),
        detail: formatBucket(point.bucket, props.period.interval, true),
        value: point[chartMetric.value],
    }));

function pulsametNote(visits: number | null): string | undefined {
    return visits === null ? undefined : `Pulsamet : ${formatNumber(visits)} ${visits > 1 ? 'visites' : 'visite'}`;
}
</script>

<template>
    <DashboardHeader :site="site" title="Cloudflare" :period="period" />

    <EmptyState
        v-if="!integration"
        title="Cloudflare n'est pas connecté à ce site"
        :description="
            canManage
                ? 'Connectez la zone Cloudflare du site, en lecture seule, pour suivre le trafic, le cache, les erreurs et la sécurité.'
                : 'Un gestionnaire du site peut connecter sa zone Cloudflare dans les réglages.'
        "
    >
        <Button v-if="canManage" as-child>
            <Link :href="settingsUrl">Ouvrir les réglages du site</Link>
        </Button>
    </EmptyState>

    <template v-else>
        <div class="space-y-1 text-sm">
            <p>
                <span class="font-medium">{{ integration.zoneName }}</span>
                <span class="text-muted-foreground"> · {{ statusLabels[integration.status] }}</span>
                <span v-if="lastSync" class="text-muted-foreground"> · dernière synchronisation le {{ lastSync }}</span>
            </p>
            <p v-if="integration.hostnames.length" class="text-muted-foreground">
                Hostnames : {{ integration.hostnames.join(', ') }}
            </p>
        </div>

        <Alert v-if="integration.status === 'a_reconnecter'" role="alert" class="border-destructive/40">
            <TriangleAlert />
            <AlertDescription>
                Cloudflare a refusé le token : la synchronisation est arrêtée. Les données déjà importées restent
                consultables.
                <Link :href="settingsUrl" class="font-medium text-primary hover:underline">
                    Reconnecter dans les réglages du site
                </Link>
            </AlertDescription>
        </Alert>
        <Alert v-else-if="integration.status === 'en_retard'" role="status">
            <TriangleAlert />
            <AlertDescription>
                Dernière synchronisation en retard<template v-if="lastSync"> (le {{ lastSync }})</template>. Les
                chiffres récents peuvent être incomplets.
            </AlertDescription>
        </Alert>
        <Alert v-else-if="integration.status === 'deconnecte'" role="status">
            <Info />
            <AlertDescription>
                Cloudflare est déconnecté : les données importées restent consultables, sans nouvelle synchronisation.
            </AlertDescription>
        </Alert>
        <Alert v-else-if="integration.status === 'synchronisation'" role="status">
            <Info />
            <AlertDescription
                >Premier import en cours : les chiffres se complètent au fil des synchronisations.</AlertDescription
            >
        </Alert>

        <StatsBoundary name="stats" :value="stats ?? undefined">
            <template #default="{ data }">
                <EmptyState v-if="data.empty" title="Aucune donnée disponible pour cette période" />

                <div v-else class="space-y-6">
                    <section class="overflow-hidden rounded-xl border bg-card" aria-label="Trafic Cloudflare">
                        <div
                            class="grid grid-cols-2 gap-px border-b bg-border lg:grid-cols-5 [&>:last-child:nth-child(odd)]:col-span-2 lg:[&>:last-child:nth-child(odd)]:col-span-1"
                        >
                            <StatCard
                                label="Requêtes"
                                :value="value(data.kpis.requests, 'requests')"
                                :change="change(data.kpis.requests)"
                            />
                            <StatCard
                                label="Visites"
                                :value="data.kpis.visits.value === null ? '-' : formatNumber(data.kpis.visits.value)"
                                :change="change(data.kpis.visits)"
                                :note="pulsametNote(data.pulsametVisits)"
                            >
                                <template #label>
                                    <TooltipProvider>
                                        <Tooltip>
                                            <TooltipTrigger as-child>
                                                <button
                                                    type="button"
                                                    aria-label="Aide sur les visites"
                                                    class="rounded-full text-muted-foreground hover:text-foreground focus-visible:ring-3 focus-visible:ring-ring/40 focus-visible:outline-none"
                                                >
                                                    <CircleHelp class="size-3.5" aria-hidden="true" />
                                                </button>
                                            </TooltipTrigger>
                                            <TooltipContent side="bottom" class="block max-w-sm space-y-2 text-left">
                                                <p>
                                                    Une visite Cloudflare est une page vue arrivant d'un autre site ou
                                                    d'un accès direct, proche d'une session. Cloudflare la compte aussi
                                                    pour les visiteurs que le script Pulsamet ne voit pas (bloqueur de
                                                    publicité, JavaScript désactivé). L'écart avec Pulsamet vient de là
                                                    et des robots que Cloudflare ne reconnaît pas.
                                                </p>
                                                <p>
                                                    Les visites sont filtrées sur les domaines du site uniquement, comme
                                                    les requêtes. Cloudflare ne fournit les visiteurs uniques que pour
                                                    la zone entière (tous les sous-domaines mélangés), c'est pourquoi
                                                    Pulsamet ne les affiche pas.
                                                </p>
                                            </TooltipContent>
                                        </Tooltip>
                                    </TooltipProvider>
                                </template>
                            </StatCard>
                            <StatCard
                                label="Octets servis"
                                :value="value(data.kpis.bytes, 'bytes', formatBytes)"
                                :change="change(data.kpis.bytes)"
                            />
                            <StatCard
                                label="Taux de cache"
                                :value="
                                    unavailable('cache')
                                        ? 'Indisponible'
                                        : data.kpis.cache.rate === null
                                          ? '-'
                                          : formatPercent(data.kpis.cache.rate * 100)
                                "
                                :change="
                                    data.kpis.cache.rate === null || data.kpis.cache.previousRate === null
                                        ? undefined
                                        : changeBetween(data.kpis.cache.rate, data.kpis.cache.previousRate)
                                "
                            />
                            <StatCard
                                label="Événements bloqués"
                                :value="value(data.kpis.blocked, 'action')"
                                :change="change(data.kpis.blocked)"
                            />
                        </div>

                        <div class="px-3 pt-5 pb-3 sm:px-5">
                            <div class="flex items-center justify-between gap-3 px-2 pb-2">
                                <h2 class="text-sm font-semibold">
                                    {{ chartMetric === 'requests' ? 'Requêtes' : 'Visites' }} dans le temps
                                </h2>
                                <Tabs v-model="chartMetric">
                                    <TabsList aria-label="Métrique de la courbe">
                                        <TabsTrigger value="requests">Requêtes</TabsTrigger>
                                        <TabsTrigger value="visits">Visites</TabsTrigger>
                                    </TabsList>
                                </Tabs>
                            </div>
                            <p
                                v-if="chartMetric === 'requests' && unavailable('requests')"
                                class="py-10 text-center text-sm text-muted-foreground"
                            >
                                Cette métrique n'est pas accessible avec votre forfait Cloudflare.
                            </p>
                            <SeriesChart
                                v-else
                                :points="points(data)"
                                :unit="chartMetric === 'requests' ? 'Requêtes' : 'Visites'"
                                :interval="period.interval"
                                :outages="outages"
                                :maintenance="maintenance"
                            />
                        </div>
                    </section>

                    <p class="text-sm text-muted-foreground">
                        <template v-if="data.kpis.cache.known">
                            Taux de cache : {{ formatNumber(data.kpis.cache.hits ?? 0) }} requêtes servies depuis le
                            cache sur {{ formatNumber(data.kpis.cache.known) }} qui l'ont atteint (hors blocages, défis
                            et statuts inconnus).
                        </template>
                        Les événements bloqués comptent l'action « block » uniquement. Une requête Cloudflare n'est pas
                        une visite : ces chiffres ne s'additionnent pas avec ceux des autres pages. La comparaison avec
                        la période précédente n'apparaît que si l'historique importé la couvre en entier.
                    </p>

                    <div class="grid gap-6 md:grid-cols-2">
                        <CloudflareBreakdown
                            title="Statut de cache"
                            label="Statut"
                            :rows="data.cache"
                            :availability="availability('cache')"
                            :estimated="data.estimated.cache"
                            :display="(code) => cacheLabels[code] ?? code"
                        />
                        <CloudflareBreakdown
                            title="Codes HTTP par classe"
                            label="Classe"
                            :rows="data.classes"
                            :availability="availability('status')"
                            :estimated="data.estimated.status"
                            note="La classe 5xx inclut les erreurs 52x détaillées à côté."
                        />
                        <CloudflareBreakdown
                            title="Erreurs 52x"
                            label="Code"
                            :rows="data.codes"
                            :availability="availability('status')"
                            :estimated="data.estimated.status"
                            :display="(code) => `${code} - ${codeLabels[code] ?? ''}`"
                        />
                        <CloudflareBreakdown
                            title="Pays"
                            label="Pays"
                            :rows="data.countries"
                            :availability="availability('country')"
                            :estimated="data.estimated.country"
                            :display="countryName"
                            note="En requêtes, pas en visiteurs."
                        />
                        <CloudflareBreakdown
                            title="Sécurité par action"
                            label="Action"
                            :rows="data.actions"
                            :availability="availability('action')"
                            :estimated="data.estimated.action"
                            :display="(action) => actionLabels[action] ?? action"
                        />
                    </div>
                </div>
            </template>
        </StatsBoundary>

        <p class="text-xs text-muted-foreground">
            Données Cloudflare, mises à jour toutes les 5 minutes avec quelques minutes de retard, estimées en cas de
            fort trafic.
        </p>
    </template>
</template>
