<script setup lang="ts">
import { formatAvailability } from '@/lib/monitoring';
import type { MonitorDay } from '@/types/monitoring';

defineProps<{ days: MonitorDay[] }>();

const colors: Record<MonitorDay['status'], string> = {
    up: 'bg-success',
    down: 'bg-destructive',
    partial: 'bg-chart-3',
    unknown: 'bg-muted-foreground/40',
};

function title(day: MonitorDay): string {
    const date = new Date(`${day.day}T00:00:00Z`).toLocaleDateString('fr-FR', {
        day: 'numeric',
        month: 'short',
        timeZone: 'UTC',
    });

    return `${date} : ${day.availability === null ? 'Aucune donnée' : formatAvailability(day.availability)}`;
}
</script>

<template>
    <div class="flex h-4 items-stretch gap-px">
        <span
            v-for="day in days"
            :key="day.day"
            :title="title(day)"
            :class="['w-[3px] rounded-[1px]', colors[day.status]]"
        />
    </div>
</template>
