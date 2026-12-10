<script setup lang="ts">
import { computed } from 'vue';
import { formatNumber } from '@/lib/format';
import type { CloudflareRow } from '@/types/dashboard';
import type { CloudflareMetric } from '@/types';

const props = withDefaults(
    defineProps<{
        title: string;
        label: string;
        rows: CloudflareRow[];
        availability?: CloudflareMetric['availability'];
        estimated?: boolean;
        display?: (value: string) => string;
        note?: string;
    }>(),
    { availability: 'available', estimated: false, display: undefined, note: undefined },
);

const maximum = computed(() => Math.max(1, ...props.rows.map((row) => row.requests)));

function text(value: string): string {
    return props.display ? props.display(value) : value === '' ? 'Non renseigné' : value;
}
</script>

<template>
    <section class="flex flex-col rounded-xl border bg-card" :aria-label="title">
        <div class="flex items-baseline justify-between gap-3 px-5 pt-4 pb-1">
            <h2 class="text-sm font-semibold">{{ title }}</h2>
            <span v-if="estimated" class="text-xs text-muted-foreground">estimé</span>
        </div>
        <p v-if="note" class="px-5 pb-1 text-xs text-muted-foreground">{{ note }}</p>

        <p
            v-if="availability === 'unavailable'"
            class="flex flex-1 items-center justify-center px-5 py-10 text-center text-sm text-muted-foreground"
        >
            Cette métrique n'est pas accessible avec votre forfait Cloudflare.
        </p>
        <p
            v-else-if="!rows.length"
            class="flex flex-1 items-center justify-center px-5 py-10 text-sm text-muted-foreground"
        >
            Aucune donnée disponible pour cette période.
        </p>

        <div v-else class="mb-3 max-h-100 overflow-y-auto overscroll-contain">
            <table class="w-full text-sm">
                <thead class="sticky top-0 z-10 bg-card">
                    <tr class="text-xs text-muted-foreground">
                        <th scope="col" class="py-2 pl-5 text-left font-normal">{{ label }}</th>
                        <th scope="col" class="pr-5 pl-6 text-right font-normal whitespace-nowrap">Requêtes</th>
                    </tr>
                </thead>
                <tbody>
                    <tr v-for="row in rows" :key="row.value" class="group">
                        <td class="w-full max-w-0 py-0.5 pl-3">
                            <div class="relative flex h-8 items-center rounded-md">
                                <span
                                    class="absolute inset-y-0 left-0 rounded-md bg-primary/10"
                                    :style="{ width: `${(row.requests / maximum) * 100}%` }"
                                    aria-hidden="true"
                                />
                                <span class="relative truncate px-2">{{ text(row.value) }}</span>
                            </div>
                        </td>
                        <td class="pr-5 pl-6 text-right font-medium whitespace-nowrap tabular-nums">
                            {{ formatNumber(row.requests) }}
                        </td>
                    </tr>
                </tbody>
            </table>
        </div>
    </section>
</template>
