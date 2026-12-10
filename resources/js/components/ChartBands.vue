<script setup lang="ts">
import type { Band } from '@/lib/chart-bands';
import type { Maintenance, Outage } from '@/types/dashboard';

defineProps<{
    outages: Band<Outage>[];
    maintenance: Band<Maintenance>[];
    top: number;
    height: number;
}>();
</script>

<template>
    <rect
        v-for="band in maintenance"
        :key="`maintenance-${band.item.title}-${band.item.startedAt}`"
        :x="band.left"
        :y="top"
        :width="band.width"
        :height="height"
        class="pointer-events-none fill-muted-foreground/15"
    />
    <rect
        v-for="band in outages"
        :key="`${band.item.monitorId}-${band.item.startedAt}`"
        :x="band.left"
        :y="top"
        :width="band.width"
        :height="height"
        class="pointer-events-none fill-destructive/15"
    />
</template>
