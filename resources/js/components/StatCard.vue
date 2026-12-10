<script setup lang="ts">
import { ArrowDownRight, ArrowUpRight } from '@lucide/vue';
import { computed } from 'vue';
import { formatChange } from '@/lib/format';

const props = withDefaults(
    defineProps<{
        label: string;
        note?: string;
        value: string;
        change?: number | null;
        lowerIsBetter?: boolean;
        selectable?: boolean;
        selected?: boolean;
    }>(),
    { note: undefined, change: undefined, lowerIsBetter: false, selectable: false, selected: false },
);

defineEmits<{ select: [] }>();

const trend = computed(() => {
    if (props.change === undefined || props.change === null || props.change === 0) {
        return null;
    }

    return { up: props.change > 0, good: props.change > 0 !== props.lowerIsBetter };
});
</script>

<template>
    <component
        :is="selectable ? 'button' : 'div'"
        :type="selectable ? 'button' : undefined"
        :aria-pressed="selectable ? selected : undefined"
        :class="[
            'relative flex flex-col gap-1.5 bg-card px-5 py-4 text-left',
            selectable &&
                'cursor-pointer transition-colors hover:bg-muted focus-visible:z-10 focus-visible:ring-3 focus-visible:ring-ring/40 focus-visible:outline-none',
            selected && 'bg-linear-to-b from-primary/8 to-primary/2 hover:bg-card',
        ]"
        @click="selectable && $emit('select')"
    >
        <span v-if="selected" class="absolute inset-x-0 top-0 h-0.5 bg-primary" aria-hidden="true" />
        <span :class="['flex items-center gap-1 text-sm', selected ? 'text-foreground' : 'text-muted-foreground']"
            >{{ label }}<slot name="label"
        /></span>
        <span
            :class="[
                'leading-none font-semibold tracking-tight whitespace-nowrap tabular-nums',
                value.length > 14 ? 'text-lg' : 'text-2xl sm:text-[1.75rem]',
            ]"
            >{{ value }}</span
        >
        <span
            v-if="change !== undefined"
            :class="[
                'flex items-center gap-0.5 text-xs font-medium tabular-nums',
                trend === null ? 'text-muted-foreground' : trend.good ? 'text-success' : 'text-destructive',
            ]"
        >
            <template v-if="trend">
                <ArrowUpRight v-if="trend.up" class="size-3.5" aria-hidden="true" />
                <ArrowDownRight v-else class="size-3.5" aria-hidden="true" />
            </template>
            {{ formatChange(change) }}
            <span class="sr-only">par rapport à la période précédente</span>
        </span>
        <span v-if="note" class="text-xs text-muted-foreground tabular-nums">{{ note }}</span>
    </component>
</template>
