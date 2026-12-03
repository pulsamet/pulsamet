<script setup lang="ts">
import { computed, ref } from 'vue';
import { displayValue, type PropertySummary } from '@/lib/event-properties';
import { formatNumber, formatPercent } from '@/lib/format';

const props = defineProps<{ property: PropertySummary }>();

const COLLAPSED = 5;
const expanded = ref(false);

const shown = computed(() => (expanded.value ? props.property.values : props.property.values.slice(0, COLLAPSED)));
const hiddenElsewhere = computed(() => props.property.distinctValues - props.property.values.length);

function share(occurrences: number): number {
    return props.property.occurrences ? (occurrences / props.property.occurrences) * 100 : 0;
}
</script>

<template>
    <section class="flex flex-col rounded-xl border bg-card" :aria-label="`Propriété ${property.key}`">
        <header class="flex items-baseline justify-between gap-3 px-5 pt-4 pb-2">
            <h3 class="truncate font-mono text-sm font-semibold">{{ property.key }}</h3>
            <span class="shrink-0 text-xs text-muted-foreground">
                {{ formatNumber(property.distinctValues) }} valeur{{ property.distinctValues > 1 ? 's' : '' }}
                <template v-if="property.isIdentifier">, identifiant</template>
            </span>
        </header>

        <ul class="space-y-0.5 px-3 pb-3 text-sm">
            <li v-for="item in shown" :key="item.value" class="group flex items-center gap-3">
                <div class="relative flex h-8 min-w-0 flex-1 items-center rounded-md">
                    <span
                        class="absolute inset-y-0 left-0 rounded-md bg-primary/10 transition-colors group-hover:bg-primary/15"
                        :style="{ width: `${share(item.occurrences)}%` }"
                        aria-hidden="true"
                    />
                    <span class="relative truncate px-2" :title="item.value">{{ displayValue(item.value) }}</span>
                </div>
                <span class="w-10 shrink-0 text-right font-medium tabular-nums">
                    {{ formatNumber(item.occurrences) }}
                </span>
                <span class="w-14 shrink-0 pr-2 text-right text-muted-foreground tabular-nums">
                    {{ formatPercent(share(item.occurrences)) }}
                </span>
            </li>
        </ul>

        <footer
            v-if="property.values.length > COLLAPSED || hiddenElsewhere > 0"
            class="mt-auto flex items-center justify-between gap-3 border-t px-5 py-2 text-xs text-muted-foreground"
        >
            <button
                v-if="property.values.length > COLLAPSED"
                type="button"
                class="hover:text-foreground"
                @click="expanded = !expanded"
            >
                {{ expanded ? 'Afficher moins' : `Afficher ${property.values.length - COLLAPSED} de plus` }}
            </button>
            <span v-if="hiddenElsewhere > 0" class="ml-auto">
                et {{ formatNumber(hiddenElsewhere) }} autre{{ hiddenElsewhere > 1 ? 's' : '' }} valeur{{
                    hiddenElsewhere > 1 ? 's' : ''
                }}
            </span>
        </footer>
    </section>
</template>
