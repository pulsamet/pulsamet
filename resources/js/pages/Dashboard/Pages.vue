<script setup lang="ts">
import BreakdownTable from '@/components/BreakdownTable.vue';
import DashboardHeader from '@/components/DashboardHeader.vue';
import StatsBoundary from '@/components/StatsBoundary.vue';
import AppLayout from '@/layouts/AppLayout.vue';
import type { DashboardFilters, DashboardPeriod, DashboardSite, PagesStats, Unavailable } from '@/types/dashboard';

defineOptions({ layout: AppLayout });

defineProps<{
    site: DashboardSite;
    period: DashboardPeriod;
    filters: DashboardFilters;
    stats?: PagesStats | Unavailable;
}>();
</script>

<template>
    <DashboardHeader :site="site" title="Pages" :period="period" :filters="filters" />

    <StatsBoundary name="stats" :value="stats">
        <template #default="{ data }">
            <div class="space-y-6">
                <BreakdownTable
                    title="Pages populaires"
                    label="Page"
                    :rows="data.top"
                    format="page"
                    filter-key="page"
                    :columns="['visitors', 'pageviews']"
                />
                <BreakdownTable
                    v-if="data.withQuery.length"
                    title="Pages avec paramètres"
                    label="Adresse"
                    :rows="data.withQuery"
                    format="address"
                    :columns="['visitors', 'pageviews']"
                />
                <div class="grid gap-6 md:grid-cols-2">
                    <BreakdownTable
                        title="Pages d'entrée"
                        label="Page"
                        :rows="data.entry"
                        format="page"
                        filter-key="page"
                        :columns="['visits']"
                    />
                    <BreakdownTable
                        title="Pages de sortie"
                        label="Page"
                        :rows="data.exit"
                        format="page"
                        filter-key="page"
                        :columns="['visits']"
                    />
                </div>
            </div>
        </template>
    </StatsBoundary>
</template>
