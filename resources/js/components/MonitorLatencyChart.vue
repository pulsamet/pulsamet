<script setup lang="ts">
import { computed, ref } from 'vue';
import { formatLatency } from '@/lib/monitoring';
import type { LatencyPoint, RealUserLatencyPoint } from '@/types/monitoring';

const props = defineProps<{ points: LatencyPoint[]; realUserPoints?: RealUserLatencyPoint[]; timezone?: string }>();

const width = 800;
const height = 240;
const margin = { top: 12, right: 12, bottom: 28, left: 56 };
const plotWidth = width - margin.left - margin.right;
const plotHeight = height - margin.top - margin.bottom;

const hovered = ref<number | null>(null);

const start = computed(() => props.points[0]?.at ?? 0);
const span = computed(() => Math.max(1, (props.points.at(-1)?.at ?? 0) - start.value));

const end = computed(() => start.value + span.value);

const realUser = computed(() =>
    (props.realUserPoints ?? []).filter((point) => point.at >= start.value && point.at <= end.value),
);

const top = computed(() => {
    const maximum = Math.max(
        10,
        ...props.points.map((point) => point.latency_ms ?? 0),
        ...realUser.value.map((point) => point.p50),
    );
    const magnitude = 10 ** Math.floor(Math.log10(maximum));
    const step = [1, 2, 5, 10].map((factor) => factor * magnitude).find((candidate) => maximum / candidate <= 4);

    return Math.ceil(maximum / (step ?? magnitude)) * (step ?? magnitude);
});

const yTicks = computed(() => Array.from({ length: 5 }, (_, index) => (top.value / 4) * index));

const x = (at: number) => margin.left + ((at - start.value) / span.value) * plotWidth;
const y = (value: number) => margin.top + plotHeight - (value / top.value) * plotHeight;

const linePath = computed(() => {
    let drawing = false;

    return props.points
        .map((point) => {
            if (point.latency_ms === null) {
                drawing = false;

                return '';
            }

            const command = drawing ? 'L' : 'M';
            drawing = true;

            return `${command}${x(point.at)},${y(point.latency_ms)}`;
        })
        .join(' ');
});

const realUserPath = computed(() =>
    realUser.value.map((point, index) => `${index === 0 ? 'M' : 'L'}${x(point.at)},${y(point.p50)}`).join(' '),
);

const failures = computed(() => props.points.filter((point) => point.down));

const xLabels = computed(() =>
    Array.from({ length: 5 }, (_, index) => {
        const at = start.value + (span.value / 4) * index;

        return {
            at,
            text: new Date(at).toLocaleString('fr-FR', {
                day: 'numeric',
                month: 'short',
                hour: '2-digit',
                minute: '2-digit',
                timeZone: props.timezone,
            }),
        };
    }),
);

function track(event: MouseEvent) {
    const bounds = (event.currentTarget as SVGRectElement).getBoundingClientRect();
    const at = start.value + ((event.clientX - bounds.left) / bounds.width) * span.value;
    let nearest = 0;

    props.points.forEach((point, index) => {
        if (Math.abs(point.at - at) < Math.abs((props.points[nearest]?.at ?? 0) - at)) {
            nearest = index;
        }
    });

    hovered.value = nearest;
}

const tooltip = computed(() => {
    const point = hovered.value === null ? undefined : props.points[hovered.value];
    const visitors = point && realUser.value.find((candidate) => candidate.at === point.at);

    return (
        point && {
            left: (x(point.at) / width) * 100,
            time: new Date(point.at).toLocaleString('fr-FR', {
                dateStyle: 'medium',
                timeStyle: 'medium',
                timeZone: props.timezone,
            }),
            value:
                point.latency_ms === null ? (point.down ? 'Échec' : 'Aucune mesure') : formatLatency(point.latency_ms),
            visitors:
                visitors && `Visiteurs réels : p50 ${formatLatency(visitors.p50)}, p95 ${formatLatency(visitors.p95)}`,
        }
    );
});
</script>

<template>
    <div class="relative">
        <svg :viewBox="`0 0 ${width} ${height}`" class="w-full" role="img" aria-label="Temps de réponse sur la période">
            <g v-for="tick in yTicks" :key="tick">
                <line :x1="margin.left" :x2="width - margin.right" :y1="y(tick)" :y2="y(tick)" stroke="var(--border)" />
                <text
                    :x="margin.left - 8"
                    :y="y(tick) + 4"
                    text-anchor="end"
                    font-size="11"
                    fill="var(--muted-foreground)"
                >
                    {{ formatLatency(tick) }}
                </text>
            </g>

            <text
                v-for="(label, index) in xLabels"
                :key="label.at"
                :x="x(label.at)"
                :y="height - 8"
                :text-anchor="index === 0 ? 'start' : index === xLabels.length - 1 ? 'end' : 'middle'"
                font-size="11"
                fill="var(--muted-foreground)"
            >
                {{ label.text }}
            </text>

            <path :d="linePath" fill="none" stroke="var(--chart-1)" stroke-width="2" stroke-linejoin="round" />
            <path
                v-if="realUser.length"
                :d="realUserPath"
                fill="none"
                stroke="var(--chart-2)"
                stroke-width="2"
                stroke-dasharray="6 4"
                stroke-linejoin="round"
            />
            <line
                v-for="point in failures"
                :key="point.at"
                :x1="x(point.at)"
                :x2="x(point.at)"
                :y1="margin.top"
                :y2="margin.top + plotHeight"
                stroke="var(--destructive)"
                stroke-opacity="0.35"
                stroke-width="2"
            />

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
            <p class="font-medium text-foreground">{{ tooltip.time }}</p>
            <p class="text-chart-1 tabular-nums">{{ tooltip.value }}</p>
            <p v-if="tooltip.visitors" class="text-chart-2 tabular-nums">{{ tooltip.visitors }}</p>
        </div>

        <div class="mt-2 flex items-center gap-4 text-xs text-muted-foreground">
            <span class="flex items-center gap-1.5"><span class="h-0.5 w-4 bg-chart-1" />Temps de réponse</span>
            <span v-if="realUser.length" class="flex items-center gap-1.5">
                <span class="h-0.5 w-4 border-t-2 border-dashed border-chart-2" />Visiteurs réels p50 (Cloudflare)
            </span>
            <span class="flex items-center gap-1.5"><span class="h-3 w-0.5 bg-destructive/40" />Échec</span>
        </div>
        <p v-if="realUser.length" class="pt-2 text-xs text-muted-foreground">
            Temps de réponse de votre serveur pour les vrais visiteurs, mesuré par Cloudflare (approximation).
        </p>
    </div>
</template>
