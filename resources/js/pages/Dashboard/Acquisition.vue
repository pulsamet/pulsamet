<script setup lang="ts">
import BreakdownTable from '../../components/BreakdownTable.vue';
import DashboardHeader from '../../components/DashboardHeader.vue';
import StatsBoundary from '../../components/StatsBoundary.vue';
import AppLayout from '../../layouts/AppLayout.vue';
import type {
    AcquisitionStats,
    DashboardFilters,
    DashboardPeriod,
    DashboardSite,
    Unavailable,
} from '../../types/dashboard';

defineOptions({ layout: AppLayout });

defineProps<{
    site: DashboardSite;
    period: DashboardPeriod;
    filters: DashboardFilters;
    stats?: AcquisitionStats | Unavailable;
}>();
</script>

<template>
    <DashboardHeader :site="site" title="Acquisition" :period="period" :filters="filters" />

    <StatsBoundary name="stats" :value="stats">
        <template #default="{ data }">
            <div class="space-y-6">
                <BreakdownTable
                    title="Sources"
                    label="Source"
                    :rows="data.sources"
                    format="source"
                    filter-key="source"
                    :columns="['visitors', 'visits']"
                />
                <div class="grid gap-6 md:grid-cols-2">
                    <BreakdownTable title="Campagnes UTM" label="Campagne" :rows="data.utmCampaigns" />
                    <BreakdownTable title="Sources UTM" label="Source" :rows="data.utmSources" />
                    <BreakdownTable title="Médiums UTM" label="Medium" :rows="data.utmMediums" />
                </div>
            </div>
        </template>
    </StatsBoundary>
</template>
