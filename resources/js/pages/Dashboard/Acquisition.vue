<script setup lang="ts">
import BreakdownTable from '@/components/BreakdownTable.vue';
import DashboardHeader from '@/components/DashboardHeader.vue';
import StatsBoundary from '@/components/StatsBoundary.vue';
import AppLayout from '@/layouts/AppLayout.vue';
import type {
    AcquisitionStats,
    DashboardFilters,
    DashboardPeriod,
    DashboardSite,
    Unavailable,
} from '@/types/dashboard';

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
                <BreakdownTable
                    title="Campagnes UTM"
                    label="Campagne"
                    :rows="data.utmCampaigns"
                    filter-key="utm_campaign"
                />
                <div class="grid gap-6 md:grid-cols-2">
                    <BreakdownTable
                        title="Sources UTM"
                        label="Source"
                        :rows="data.utmSources"
                        filter-key="utm_source"
                    />
                    <BreakdownTable
                        title="Médiums UTM"
                        label="Medium"
                        :rows="data.utmMediums"
                        filter-key="utm_medium"
                    />
                    <BreakdownTable title="Termes UTM" label="Terme" :rows="data.utmTerms" filter-key="utm_term" />
                    <BreakdownTable
                        title="Contenus UTM"
                        label="Contenu"
                        :rows="data.utmContents"
                        filter-key="utm_content"
                    />
                </div>
            </div>
        </template>
    </StatsBoundary>
</template>
