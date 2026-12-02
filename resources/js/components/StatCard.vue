<script setup lang="ts">
import { computed } from 'vue';
import { formatChange } from '../lib/format';

const props = withDefaults(
    defineProps<{
        label: string;
        value: string;
        change?: number | null;
        lowerIsBetter?: boolean;
    }>(),
    { change: undefined, lowerIsBetter: false },
);

const tone = computed(() => {
    if (props.change === undefined || props.change === null || props.change === 0) {
        return 'text-muted';
    }

    return props.change > 0 !== props.lowerIsBetter ? 'text-success' : 'text-danger';
});
</script>

<template>
    <div class="rounded-xl border border-border bg-surface p-4">
        <p class="text-xs font-medium text-muted">{{ label }}</p>
        <p class="mt-2 text-2xl font-semibold tabular-nums">{{ value }}</p>
        <p v-if="change !== undefined" :class="['mt-1 text-xs tabular-nums', tone]">
            {{ formatChange(change) }}
            <span class="text-muted">vs période précédente</span>
        </p>
    </div>
</template>
