<script setup lang="ts">
import { computed, ref } from 'vue';
import { formatBucket, formatLocalDateTime, formatNumber } from '@/lib/format';
import type { Metric, Outage, SeriesPoint } from '@/types/dashboard';

const props = defineProps<{
    current: SeriesPoint[];
    previous: SeriesPoint[];
    metric: Metric;
    metricLabel: string;
    interval: 'day' | 'hour';
    outages?: Outage[];
}>();

const width = 800;
const height = 280;
const margin = { top: 12, right: 12, bottom: 28, left: 48 };
const plotWidth = width - margin.left - margin.right;
const plotHeight = height - margin.top - margin.bottom;

const hovered = ref<number | null>(null);

const values = computed(() => props.current.map((point) => point[props.metric]));
const previousValues = computed(() => props.previous.map((point) => point[props.metric]));

const top = computed(() => {
    const maximum = Math.max(4, ...values.value, ...previousValues.value);
    const magnitude = 10 ** Math.floor(Math.log10(maximum));
    const step = [1, 2, 5, 10].map((factor) => factor * magnitude).find((candidate) => maximum / candidate <= 5);

    return Math.ceil(maximum / (step ?? magnitude)) * (step ?? magnitude);
});

const yTicks = computed(() => Array.from({ length: 5 }, (_, index) => (top.value / 4) * index));

function x(index: number, count: number): number {
    return margin.left + (count <= 1 ? plotWidth / 2 : (index / (count - 1)) * plotWidth);
}

function y(value: number): number {
    return margin.top + plotHeight - (value / top.value) * plotHeight;
}

function path(series: number[]): string {
    return series.map((value, index) => `${index === 0 ? 'M' : 'L'}${x(index, series.length)},${y(value)}`).join(' ');
}

const currentPath = computed(() => path(values.value));
const previousPath = computed(() => path(previousValues.value));
const areaPath = computed(() => {
    const count = values.value.length;

    if (count === 0) {
        return '';
    }

    return `${currentPath.value} L${x(count - 1, count)},${y(0)} L${x(0, count)},${y(0)} Z`;
});

const xLabels = computed(() => {
    const count = props.current.length;
    const labels = Math.min(count, 6);

    return Array.from({ length: labels }, (_, index) => {
        const position = labels === 1 ? 0 : Math.round((index / (labels - 1)) * (count - 1));

        return { position, text: formatBucket(props.current[position]?.bucket ?? '', props.interval) };
    });
});

const MINIMUM_OUTAGE_WIDTH = 3;

function localMs(value: string): number {
    return Date.parse(`${value.slice(0, 19).replace(' ', 'T')}Z`);
}

const outageBands = computed(() => {
    const count = props.current.length;
    const first = props.current[0];

    if (count === 0 || first === undefined) {
        return [];
    }

    const start = localMs(props.interval === 'hour' ? first.bucket : `${first.bucket.slice(0, 10)}T00:00:00`);
    const step = props.interval === 'hour' ? 3_600_000 : 86_400_000;
    const position = (value: string) => Math.min(count - 1, Math.max(0, (localMs(value) - start) / step));

    return (props.outages ?? []).map((outage) => {
        const from = position(outage.startedAt);
        const to = outage.endedAt === null ? count - 1 : position(outage.endedAt);
        const left = x(from, count);
        const width = Math.max(MINIMUM_OUTAGE_WIDTH, x(to, count) - left);

        return { outage, from, to, left: Math.min(left, margin.left + plotWidth - width), width };
    });
});

function outagesAt(index: number) {
    return outageBands.value.filter((band) => index >= band.from - 0.5 && index <= band.to + 0.5);
}

function describe(outage: Outage): string {
    const end = outage.endedAt === null ? 'en cours' : `à ${formatLocalDateTime(outage.endedAt)}`;

    return `Panne : ${outage.monitorName}, de ${formatLocalDateTime(outage.startedAt)} ${end}`;
}

function track(event: MouseEvent) {
    const target = event.currentTarget as SVGRectElement;
    const bounds = target.getBoundingClientRect();
    const count = props.current.length;
    const ratio = (event.clientX - bounds.left) / bounds.width;

    hovered.value = count <= 1 ? 0 : Math.min(count - 1, Math.max(0, Math.round(ratio * (count - 1))));
}

const tooltip = computed(() => {
    const index = hovered.value;
    const point = index === null ? undefined : props.current[index];

    if (index === null || point === undefined) {
        return null;
    }

    const before = props.previous[index];

    return {
        left: (x(index, props.current.length) / width) * 100,
        outages: outagesAt(index).map((band) => describe(band.outage)),
        current: { label: formatBucket(point.bucket, props.interval, true), value: point[props.metric] },
        previous: before && {
            label: formatBucket(before.bucket, props.interval, true),
            value: before[props.metric],
        },
    };
});
</script>

<template>
    <div class="relative">
        <svg
            :viewBox="`0 0 ${width} ${height}`"
            class="w-full"
            role="img"
            :aria-label="`${metricLabel} sur la période, comparés à la période précédente`"
        >
            <defs>
                <linearGradient id="line-area" x1="0" y1="0" x2="0" y2="1">
                    <stop offset="0%" stop-color="var(--chart-1)" stop-opacity="0.35" />
                    <stop offset="100%" stop-color="var(--chart-1)" stop-opacity="0" />
                </linearGradient>
            </defs>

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
                :x="x(label.position, current.length)"
                :y="height - 8"
                :text-anchor="label.position === 0 ? 'start' : label.position === current.length - 1 ? 'end' : 'middle'"
                font-size="11"
                fill="var(--muted-foreground)"
            >
                {{ label.text }}
            </text>

            <rect
                v-for="band in outageBands"
                :key="`${band.outage.monitorId}-${band.outage.startedAt}`"
                :x="band.left"
                :y="margin.top"
                :width="band.width"
                :height="plotHeight"
                class="pointer-events-none fill-destructive/15"
            />

            <path :d="areaPath" fill="url(#line-area)" />
            <path
                :d="previousPath"
                fill="none"
                stroke="var(--muted-foreground)"
                stroke-width="1.5"
                stroke-dasharray="4 4"
                opacity="0.7"
            />
            <path :d="currentPath" fill="none" stroke="var(--chart-1)" stroke-width="2" stroke-linejoin="round" />

            <g v-if="tooltip && hovered !== null">
                <line
                    :x1="x(hovered, current.length)"
                    :x2="x(hovered, current.length)"
                    :y1="margin.top"
                    :y2="margin.top + plotHeight"
                    stroke="var(--muted-foreground)"
                    stroke-dasharray="2 3"
                />
                <circle :cx="x(hovered, current.length)" :cy="y(values[hovered] ?? 0)" r="4" fill="var(--chart-1)" />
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
            <p class="font-medium text-foreground">{{ tooltip.current.label }}</p>
            <p class="text-chart-1 tabular-nums">{{ metricLabel }} : {{ formatNumber(tooltip.current.value) }}</p>
            <p v-for="line in tooltip.outages" :key="line" class="mt-1 text-destructive">{{ line }}</p>
            <template v-if="tooltip.previous">
                <p class="mt-1 text-muted-foreground">{{ tooltip.previous.label }}</p>
                <p class="text-muted-foreground tabular-nums">
                    {{ metricLabel }} : {{ formatNumber(tooltip.previous.value) }}
                </p>
            </template>
        </div>

        <div class="mt-2 flex items-center gap-4 text-xs text-muted-foreground">
            <span class="flex items-center gap-1.5"><span class="h-0.5 w-4 bg-chart-1" />Période</span>
            <span class="flex items-center gap-1.5"
                ><span class="h-0.5 w-4 border-t border-dashed border-muted-foreground" />Période précédente</span
            >
            <span v-if="outageBands.length" class="flex items-center gap-1.5"
                ><span class="h-3 w-3 bg-destructive/15" />Panne</span
            >
        </div>
    </div>
</template>
