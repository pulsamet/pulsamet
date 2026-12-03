<script setup lang="ts">
import { computed } from 'vue';
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import { formatChange } from '@/lib/format';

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
        return 'text-muted-foreground';
    }

    return props.change > 0 !== props.lowerIsBetter ? 'text-success' : 'text-destructive';
});
</script>

<template>
    <Card size="sm">
        <CardHeader>
            <CardTitle class="text-sm font-medium text-muted-foreground">{{ label }}</CardTitle>
        </CardHeader>
        <CardContent>
            <p class="text-2xl font-semibold tabular-nums">{{ value }}</p>
            <p v-if="change !== undefined" :class="['mt-1 text-xs tabular-nums', tone]">
                {{ formatChange(change) }}
                <span class="text-muted-foreground">vs période précédente</span>
            </p>
        </CardContent>
    </Card>
</template>
