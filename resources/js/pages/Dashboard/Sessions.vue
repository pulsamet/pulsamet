<script setup lang="ts">
import { Form, Link, usePage } from '@inertiajs/vue3';
import { ChevronRight } from '@lucide/vue';
import DashboardHeader from '@/components/DashboardHeader.vue';
import EmptyState from '@/components/EmptyState.vue';
import StatsBoundary from '@/components/StatsBoundary.vue';
import { Button } from '@/components/ui/button';
import AppLayout from '@/layouts/AppLayout.vue';
import { countryName, deviceName, formatDateTime, formatDuration } from '@/lib/format';
import { urlWith } from '@/lib/url';
import type {
    DashboardFilters,
    DashboardPeriod,
    DashboardSite,
    Unavailable,
    VisitsStats,
    VisitSummary,
} from '@/types/dashboard';
import type { SharedProps } from '@/types';
import { computed, ref } from 'vue';

defineOptions({ layout: AppLayout });

const props = defineProps<{
    site: DashboardSite;
    period: DashboardPeriod;
    filters: DashboardFilters;
    stats?: VisitsStats | Unavailable;
}>();

const page = usePage<SharedProps>();
const canManage = computed(() => page.props.sites.find((site) => site.id === props.site.id)?.canManage ?? false);
const confirmingClear = ref(false);

function clearUrl(): string {
    return `/sites/${props.site.id}/instant-sessions${new URL(page.url, window.location.origin).search}`;
}

function pageUrl(offset: number): string {
    return urlWith(page.url, { offset: offset > 0 ? String(offset) : null });
}

function instantUrl(include: boolean): string {
    return urlWith(page.url, { instant: include ? 'true' : null, offset: null });
}

function pagesLabel(visit: VisitSummary): string {
    const pages = `${visit.pageviews} page${visit.pageviews > 1 ? 's' : ''}`;

    return visit.customEvents ? `${pages}, ${visit.customEvents} événement${visit.customEvents > 1 ? 's' : ''}` : pages;
}

function origin(visit: VisitSummary): string {
    return visit.utmCampaign ? `${visit.source}, campagne ${visit.utmCampaign}` : visit.source;
}
</script>

<template>
    <DashboardHeader :site="props.site" title="Sessions" :period="period" :filters="filters" />

    <StatsBoundary name="stats" :value="stats">
        <template #default="{ data }">
            <div class="space-y-4">
                <div
                    v-if="data.includeInstant || data.instantCount > 0"
                    class="flex flex-wrap items-center justify-between gap-x-4 gap-y-2 rounded-lg border bg-muted/40 px-4 py-2.5 text-sm"
                >
                    <p class="text-muted-foreground">
                        <template v-if="data.includeInstant">
                            Les sessions de 0 s sont affichées : robots probables ou départs immédiats.
                        </template>
                        <template v-else>
                            {{ data.instantCount }} session{{ data.instantCount > 1 ? 's' : '' }} de 0 s masquée{{
                                data.instantCount > 1 ? 's' : ''
                            }}
                            : robots probables ou départs immédiats.
                        </template>
                    </p>
                    <Form
                        v-if="canManage && confirmingClear"
                        :action="clearUrl()"
                        method="delete"
                        class="flex flex-wrap items-center gap-2"
                        #default="{ processing }"
                        @success="confirmingClear = false"
                    >
                        <span class="text-muted-foreground">Suppression définitive.</span>
                        <Button type="submit" variant="destructive" size="sm" :disabled="processing">
                            Supprimer {{ data.instantCount }} session{{ data.instantCount > 1 ? 's' : '' }}
                        </Button>
                        <Button type="button" variant="ghost" size="sm" @click="confirmingClear = false"
                            >Annuler</Button
                        >
                    </Form>
                    <div v-else class="flex flex-wrap items-center gap-2">
                        <Button
                            v-if="canManage && data.instantCount > 0"
                            variant="ghost"
                            size="sm"
                            @click="confirmingClear = true"
                        >
                            Supprimer les sessions de 0 s
                        </Button>
                        <Button variant="outline" size="sm" as-child>
                            <Link :href="instantUrl(!data.includeInstant)" preserve-scroll>
                                {{ data.includeInstant ? 'Masquer les sessions de 0 s' : 'Voir les robots potentiels' }}
                            </Link>
                        </Button>
                    </div>
                </div>

                <EmptyState
                    v-if="!data.visits.length"
                    title="Aucune session sur cette période"
                    description="Changez de période ou retirez un filtre pour voir d'autres sessions."
                />

                <ul v-else class="divide-y rounded-xl border bg-card">
                    <li v-for="visit in data.visits" :key="visit.id">
                        <Link
                            :href="`/sites/${site.id}/sessions/${visit.id}`"
                            class="group grid gap-x-6 gap-y-1 px-5 py-3.5 text-sm transition-colors hover:bg-muted/50 sm:grid-cols-[9.5rem_minmax(0,1fr)_minmax(0,14rem)_1rem] sm:items-center"
                        >
                            <span class="tabular-nums">
                                <span class="font-medium">{{ formatDateTime(visit.startedAt, site.timezone) }}</span>
                                <span class="block text-xs text-muted-foreground">
                                    {{ formatDuration(visit.durationSeconds) }}
                                </span>
                            </span>

                            <span class="min-w-0">
                                <span class="flex min-w-0 items-center gap-1.5 font-medium">
                                    <span class="truncate">{{ visit.entryPage || '/' }}</span>
                                    <template v-if="visit.pageviews > 1 && visit.exitPage !== visit.entryPage">
                                        <span class="text-muted-foreground" aria-label="puis">→</span>
                                        <span class="truncate">{{ visit.exitPage }}</span>
                                    </template>
                                </span>
                                <span class="block text-xs text-muted-foreground">
                                    {{ pagesLabel(visit) }}, depuis {{ origin(visit) }}
                                </span>
                            </span>

                            <span class="min-w-0 text-xs text-muted-foreground sm:text-right">
                                <span class="block truncate text-foreground">{{ countryName(visit.country) }}</span>
                                <span class="block truncate">
                                    {{ deviceName(visit.device) }}, {{ visit.browser }}, {{ visit.os }}
                                </span>
                            </span>

                            <ChevronRight
                                class="hidden size-4 text-muted-foreground transition-transform group-hover:translate-x-0.5 sm:block"
                                aria-hidden="true"
                            />
                        </Link>
                    </li>
                </ul>

                <nav
                    v-if="data.offset > 0 || data.hasMore"
                    class="flex items-center justify-between"
                    aria-label="Pagination des sessions"
                >
                    <Button v-if="data.offset > 0" variant="outline" size="sm" as-child>
                        <Link :href="pageUrl(Math.max(0, data.offset - data.perPage))" preserve-scroll>
                            Plus récentes
                        </Link>
                    </Button>
                    <span v-else />
                    <Button v-if="data.hasMore" variant="outline" size="sm" as-child>
                        <Link :href="pageUrl(data.offset + data.perPage)" preserve-scroll>Plus anciennes</Link>
                    </Button>
                </nav>
            </div>
        </template>
    </StatsBoundary>
</template>
