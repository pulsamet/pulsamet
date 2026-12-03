<script setup lang="ts">
import BreakdownTable from '@/components/BreakdownTable.vue';
import DashboardHeader from '@/components/DashboardHeader.vue';
import GeoipAttribution from '@/components/GeoipAttribution.vue';
import StatsBoundary from '@/components/StatsBoundary.vue';
import AppLayout from '@/layouts/AppLayout.vue';
import type { AudienceStats, DashboardFilters, DashboardPeriod, DashboardSite, Unavailable } from '@/types/dashboard';

defineOptions({ layout: AppLayout });

defineProps<{
    site: DashboardSite;
    period: DashboardPeriod;
    filters: DashboardFilters;
    stats?: AudienceStats | Unavailable;
}>();
</script>

<template>
    <DashboardHeader :site="site" title="Audience" :period="period" :filters="filters" />

    <StatsBoundary name="stats" :value="stats">
        <template #default="{ data }">
            <div class="grid gap-6 md:grid-cols-2">
                <BreakdownTable title="Navigateurs" label="Navigateur" :rows="data.browsers" filter-key="browser" />
                <BreakdownTable
                    title="Versions des navigateurs"
                    label="Version"
                    :rows="data.browserVersions"
                    filter-key="browser_version"
                />
                <BreakdownTable title="Systèmes d'exploitation" label="Système" :rows="data.systems" filter-key="os" />
                <BreakdownTable title="Appareils" label="Appareil" :rows="data.devices" filter-key="device" />
                <BreakdownTable
                    title="Pays"
                    label="Pays"
                    :rows="data.countries"
                    format="country"
                    filter-key="country"
                />
                <BreakdownTable title="Langues" label="Langue" :rows="data.languages" />
            </div>

            <GeoipAttribution class="mt-4" />
        </template>
    </StatsBoundary>
</template>
