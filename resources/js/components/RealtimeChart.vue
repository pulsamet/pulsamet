<script setup lang="ts">
import { computed, ref } from 'vue';
import { formatClock, formatNumber } from '@/lib/format';
import type { RealtimeMinute } from '@/types/dashboard';

const props = defineProps<{
    minutes: RealtimeMinute[];
    timezone: string;
}>();

const width = 600;
const height = 200;
const margin = { top: 10, right: 8, bottom: 24, left: 32 };
const plotWidth = width - margin.left - margin.right;
const plotHeight = height - margin.top - margin.bottom;

const hovered = ref<number | null>(null);

const top = computed(() => {
    const maximum = Math.max(
        4,
        ...props.minutes.flatMap((minute) => [minute.pageviews, minute.visitors, minute.previousPageviews]),
    );

    return Math.ceil(maximum / 4) * 4;
});

const yTicks = computed(() => Array.from({ length: 5 }, (_, index) => (top.value / 4) * index));
const slot = computed(() => plotWidth / Math.max(1, props.minutes.length));

function clock(timestamp: number): string {
    return formatClock(timestamp, props.timezone).slice(0, 5);
}

function x(index: number): number {
    return margin.left + slot.value * (index + 0.5);
}

function y(value: number): number {
    return margin.top + plotHeight - (value / top.value) * plotHeight;
}

function line(select: (minute: RealtimeMinute) => number): string {
    return props.minutes.map((minute, index) => `${index === 0 ? 'M' : 'L'}${x(index)},${y(select(minute))}`).join(' ');
}

const visitorsPath = computed(() => line((minute) => minute.visitors));
const previousPath = computed(() => line((minute) => minute.previousPageviews));

const ticks = computed(() =>
    props.minutes.flatMap((minute, index) =>
        Math.floor(minute.minute / 60_000) % 5 === 0 ? [{ index, text: clock(minute.minute) }] : [],
    ),
);

const tooltip = computed(() => {
    const index = hovered.value;
    const minute = index === null ? undefined : props.minutes[index];

    if (index === null || minute === undefined) {
        return null;
    }

    return { left: (x(index) / width) * 100, minute };
});

const summary = computed(() => {
    const pageviews = props.minutes.reduce((total, minute) => total + minute.pageviews, 0);

    return `Pages vues et visiteurs par minute sur les 30 dernières minutes, ${formatNumber(pageviews)} pages vues au total`;
});

function track(event: MouseEvent) {
    const bounds = (event.currentTarget as SVGRectElement).getBoundingClientRect();
    const ratio = (event.clientX - bounds.left) / bounds.width;

    hovered.value = Math.min(props.minutes.length - 1, Math.max(0, Math.floor(ratio * props.minutes.length)));
}
</script>

<template>
    <div class="relative">
        <svg :viewBox="`0 0 ${width} ${height}`" class="w-full" role="img" :aria-label="summary">
            <g v-for="tick in yTicks" :key="tick">
                <line :x1="margin.left" :x2="width - margin.right" :y1="y(tick)" :y2="y(tick)" stroke="var(--border)" />
                <text
                    :x="margin.left - 6"
                    :y="y(tick) + 4"
                    text-anchor="end"
                    font-size="10"
                    fill="var(--muted-foreground)"
                >
                    {{ formatNumber(tick) }}
                </text>
            </g>

            <text
                v-for="tick in ticks"
                :key="tick.index"
                :x="x(tick.index)"
                :y="height - 6"
                text-anchor="middle"
                font-size="10"
                fill="var(--muted-foreground)"
            >
                {{ tick.text }}
            </text>

            <rect
                v-for="(minute, index) in minutes"
                :key="minute.minute"
                :x="x(index) - slot * 0.35"
                :y="y(minute.pageviews)"
                :width="slot * 0.7"
                :height="y(0) - y(minute.pageviews)"
                rx="1.5"
                fill="var(--chart-1)"
                :opacity="hovered === null || hovered === index ? 0.85 : 0.5"
            />

            <path
                :d="previousPath"
                fill="none"
                stroke="var(--muted-foreground)"
                stroke-width="1.5"
                stroke-dasharray="4 4"
                opacity="0.6"
            />
            <path
                :d="visitorsPath"
                fill="none"
                stroke="var(--chart-2)"
                stroke-width="2"
                stroke-linejoin="round"
                stroke-linecap="round"
            />

            <g v-if="hovered !== null && minutes[hovered]">
                <line
                    :x1="x(hovered)"
                    :x2="x(hovered)"
                    :y1="margin.top"
                    :y2="margin.top + plotHeight"
                    stroke="var(--muted-foreground)"
                    stroke-dasharray="2 3"
                />
                <circle :cx="x(hovered)" :cy="y(minutes[hovered]!.visitors)" r="3.5" fill="var(--chart-2)" />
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
            class="pointer-events-none absolute top-1 z-10 -translate-x-1/2 rounded-lg border border-border bg-background px-3 py-2 text-xs whitespace-nowrap shadow-lg"
            :style="{ left: `clamp(70px, ${tooltip.left}%, calc(100% - 70px))` }"
        >
            <p class="font-medium text-foreground">{{ clock(tooltip.minute.minute) }}</p>
            <p class="tabular-nums" style="color: var(--chart-1)">
                Pages vues : {{ formatNumber(tooltip.minute.pageviews) }}
            </p>
            <p class="tabular-nums" style="color: var(--chart-2)">
                Visiteurs : {{ formatNumber(tooltip.minute.visitors) }}
            </p>
            <p class="text-muted-foreground tabular-nums">
                Hier (pages vues) : {{ formatNumber(tooltip.minute.previousPageviews) }}
            </p>
        </div>

        <div class="mt-2 flex flex-wrap items-center gap-x-4 gap-y-1 text-xs text-muted-foreground">
            <span class="flex items-center gap-1.5"><span class="size-2.5 rounded-sm bg-chart-1" />Pages vues</span>
            <span class="flex items-center gap-1.5"><span class="h-0.5 w-4 bg-chart-2" />Visiteurs</span>
            <span class="flex items-center gap-1.5"
                ><span class="h-0 w-4 border-t border-dashed border-muted-foreground" />Pages vues hier</span
            >
        </div>

        <table class="sr-only">
            <caption>
                Détail par minute
            </caption>
            <thead>
                <tr>
                    <th scope="col">Heure</th>
                    <th scope="col">Pages vues</th>
                    <th scope="col">Visiteurs</th>
                    <th scope="col">Pages vues hier</th>
                </tr>
            </thead>
            <tbody>
                <tr v-for="minute in minutes" :key="minute.minute">
                    <th scope="row">{{ clock(minute.minute) }}</th>
                    <td>{{ minute.pageviews }}</td>
                    <td>{{ minute.visitors }}</td>
                    <td>{{ minute.previousPageviews }}</td>
                </tr>
            </tbody>
        </table>
    </div>
</template>
