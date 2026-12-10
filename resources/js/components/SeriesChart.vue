<script setup lang="ts">
import { computed, ref } from 'vue';
import ChartBands from '@/components/ChartBands.vue';
import ChartBandsLegend from '@/components/ChartBandsLegend.vue';
import ChartBandsTooltip from '@/components/ChartBandsTooltip.vue';
import { bandsAt, bandsFor, describeMaintenance, describeOutage } from '@/lib/chart-bands';
import { hoveredIndex, niceCeiling, sampledPositions } from '@/lib/chart';
import { formatLocalDateTime, formatNumber } from '@/lib/format';
import type { Maintenance, Outage } from '@/types/dashboard';

export interface SeriesPoint {
    /** Heure locale du site : positionne les pannes et maintenances. */
    bucket?: string;
    label: string;
    detail: string;
    /** `null` : pas de donnée sur ce créneau, la courbe s'interrompt au lieu de tomber à zéro. */
    value: number | null;
    reference?: number | null;
}

const props = withDefaults(
    defineProps<{
        points: SeriesPoint[];
        unit: string;
        referenceLabel?: string;
        color?: string;
        interval?: 'day' | 'hour';
        outages?: Outage[];
        maintenance?: Maintenance[];
    }>(),
    { referenceLabel: undefined, color: 'var(--chart-1)', interval: 'day', outages: () => [], maintenance: () => [] },
);

const width = 800;
const height = 220;
const margin = { top: 12, right: 12, bottom: 28, left: 48 };
const plotWidth = width - margin.left - margin.right;
const plotHeight = height - margin.top - margin.bottom;

const hovered = ref<number | null>(null);

const top = computed(() => {
    const maximum = Math.max(4, ...props.points.flatMap((point) => [point.value ?? 0, point.reference ?? 0]));

    return niceCeiling(maximum, 5);
});

const yTicks = computed(() => Array.from({ length: 5 }, (_, index) => (top.value / 4) * index));

function x(index: number): number {
    const count = props.points.length;

    return margin.left + (count <= 1 ? plotWidth / 2 : (index / (count - 1)) * plotWidth);
}

function y(value: number): number {
    return margin.top + plotHeight - (value / top.value) * plotHeight;
}

function path(values: (number | null | undefined)[]): string {
    let drawing = false;

    return values
        .map((value, index) => {
            if (value === null || value === undefined) {
                drawing = false;

                return '';
            }

            const command = drawing ? 'L' : 'M';
            drawing = true;

            return `${command}${x(index)},${y(value)}`;
        })
        .join(' ');
}

const linePath = computed(() => path(props.points.map((point) => point.value)));
const referencePath = computed(() => path(props.points.map((point) => point.reference)));
const hasReference = computed(() => props.points.some((point) => point.reference != null));

// Un point isolé entre deux trous n'a pas de segment : on le dessine.
const isolated = computed(() =>
    props.points.flatMap((point, index) =>
        point.value !== null && props.points[index - 1]?.value == null && props.points[index + 1]?.value == null
            ? [index]
            : [],
    ),
);

const xLabels = computed(() =>
    sampledPositions(props.points.length).map((position) => ({
        position,
        text: props.points[position]?.label ?? '',
    })),
);

const buckets = computed(() => props.points.map((point) => point.bucket ?? ''));
const outageBands = computed(() => bandsFor(props.outages, buckets.value, props.interval, x, margin.left + plotWidth));
const maintenanceBands = computed(() =>
    bandsFor(props.maintenance, buckets.value, props.interval, x, margin.left + plotWidth),
);

function track(event: MouseEvent) {
    hovered.value = hoveredIndex(event, props.points.length);
}

const tooltip = computed(() => {
    const index = hovered.value;
    const point = index === null ? undefined : props.points[index];

    return point && index !== null
        ? {
              point,
              left: (x(index) / width) * 100,
              outages: bandsAt(outageBands.value, index).map((band) => describeOutage(band.item, formatLocalDateTime)),
              maintenance: bandsAt(maintenanceBands.value, index).map((band) =>
                  describeMaintenance(band.item, formatLocalDateTime),
              ),
          }
        : null;
});
</script>

<template>
    <div class="relative">
        <svg :viewBox="`0 0 ${width} ${height}`" class="w-full" role="img" :aria-label="unit">
            <g v-for="tick in yTicks" :key="tick">
                <line :x1="margin.left" :x2="width - margin.right" :y1="y(tick)" :y2="y(tick)" stroke="var(--border)" />
                <text
                    :x="margin.left - 8"
                    :y="y(tick) + 4"
                    text-anchor="end"
                    font-size="11"
                    fill="var(--muted-foreground)"
                >
                    {{ formatNumber(Math.round(tick)) }}
                </text>
            </g>

            <text
                v-for="label in xLabels"
                :key="label.position"
                :x="x(label.position)"
                :y="height - 8"
                :text-anchor="label.position === 0 ? 'start' : label.position === points.length - 1 ? 'end' : 'middle'"
                font-size="11"
                fill="var(--muted-foreground)"
            >
                {{ label.text }}
            </text>

            <ChartBands :outages="outageBands" :maintenance="maintenanceBands" :top="margin.top" :height="plotHeight" />

            <path
                v-if="hasReference"
                :d="referencePath"
                fill="none"
                stroke="var(--muted-foreground)"
                stroke-width="1.5"
                stroke-dasharray="4 4"
                opacity="0.7"
            />
            <path :d="linePath" fill="none" :stroke="color" stroke-width="2" stroke-linejoin="round" />
            <circle
                v-for="index in isolated"
                :key="index"
                :cx="x(index)"
                :cy="y(points[index]?.value ?? 0)"
                r="2.5"
                :fill="color"
            />

            <g v-if="tooltip && hovered !== null">
                <line
                    :x1="x(hovered)"
                    :x2="x(hovered)"
                    :y1="margin.top"
                    :y2="margin.top + plotHeight"
                    stroke="var(--muted-foreground)"
                    stroke-dasharray="2 3"
                />
                <circle
                    v-if="tooltip.point.value !== null"
                    :cx="x(hovered)"
                    :cy="y(tooltip.point.value)"
                    r="4"
                    :fill="color"
                />
            </g>

            <rect
                :x="margin.left"
                :y="margin.top"
                :width="plotWidth"
                :height="plotHeight"
                fill="transparent"
                @mousemove="track"
                @mouseleave="hovered = null"
            />
        </svg>

        <div
            v-if="tooltip"
            class="pointer-events-none absolute top-2 z-10 -translate-x-1/2 rounded-lg border border-border bg-background px-3 py-2 text-xs shadow-lg"
            :style="{ left: `clamp(80px, ${tooltip.left}%, calc(100% - 80px))` }"
        >
            <p class="font-medium text-foreground">{{ tooltip.point.detail }}</p>
            <p v-if="tooltip.point.value !== null" class="tabular-nums" :style="{ color }">
                {{ unit }} : {{ formatNumber(tooltip.point.value) }}
            </p>
            <p v-else class="text-muted-foreground">Pas de donnée</p>
            <ChartBandsTooltip :outages="tooltip.outages" :maintenance="tooltip.maintenance" />
            <p v-if="tooltip.point.reference != null" class="text-muted-foreground tabular-nums">
                {{ referenceLabel }} : {{ formatNumber(Math.round(tooltip.point.reference)) }}
            </p>
        </div>

        <div class="mt-2 flex items-center gap-4 text-xs text-muted-foreground">
            <span class="flex items-center gap-1.5"
                ><span class="h-0.5 w-4" :style="{ background: color }" />{{ unit }}</span
            >
            <span v-if="hasReference" class="flex items-center gap-1.5"
                ><span class="h-0.5 w-4 border-t border-dashed border-muted-foreground" />{{ referenceLabel }}</span
            >
            <ChartBandsLegend :outages="outageBands.length > 0" :maintenance="maintenanceBands.length > 0" />
        </div>
    </div>
</template>
