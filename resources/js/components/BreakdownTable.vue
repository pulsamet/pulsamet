<script setup lang="ts">
import { Link, usePage } from '@inertiajs/vue3';
import { computed } from 'vue';
import { countryName, formatNumber } from '../lib/format';
import { urlWith } from '../lib/url';
import type { FilterKey, Metric, RankedRow } from '../types/dashboard';
import AppCard from './AppCard.vue';

const props = withDefaults(
    defineProps<{
        title: string;
        label: string;
        rows: RankedRow[];
        format?: 'text' | 'country' | 'source' | 'page';
        filterKey?: FilterKey;
        columns?: Metric[];
    }>(),
    { format: 'text', filterKey: undefined, columns: () => ['visitors'] },
);

const page = usePage();

const columnLabels: Record<Metric, string> = {
    visitors: 'Visiteurs',
    visits: 'Visites',
    pageviews: 'Pages vues',
};

const maximum = computed(() => Math.max(1, ...props.rows.map((row) => row[props.columns[0] ?? 'visitors'])));

function display(value: string): string {
    switch (props.format) {
        case 'country':
            return countryName(value);
        case 'source':
            return value === '' ? 'Direct' : value;
        case 'page':
            return value;
        default:
            return value === '' ? 'Non renseigné' : value;
    }
}

function href(row: RankedRow): string | null {
    if (props.filterKey === undefined || (row.value === '' && props.format !== 'source')) {
        return null;
    }

    return urlWith(page.url, { [props.filterKey]: row.value === '' ? 'Direct' : row.value });
}

function width(row: RankedRow): string {
    return `${(row[props.columns[0] ?? 'visitors'] / maximum.value) * 100}%`;
}
</script>

<template>
    <AppCard :title="title">
        <p v-if="!rows.length" class="py-8 text-center text-sm text-muted">Aucune donnée sur cette période.</p>

        <table v-else class="w-full text-sm">
            <thead>
                <tr class="text-left text-xs text-muted">
                    <th scope="col" class="pb-2 font-medium">{{ label }}</th>
                    <th v-for="column in columns" :key="column" scope="col" class="pb-2 pl-3 text-right font-medium">
                        {{ columnLabels[column] }}
                    </th>
                </tr>
            </thead>
            <tbody>
                <tr v-for="row in rows" :key="row.value" class="group">
                    <td class="relative max-w-0 py-1.5">
                        <span
                            class="absolute inset-y-1 left-0 rounded bg-accent/15"
                            :style="{ width: width(row) }"
                            aria-hidden="true"
                        />
                        <Link
                            v-if="href(row)"
                            :href="href(row) ?? ''"
                            preserve-scroll
                            class="relative block truncate px-2 hover:text-accent"
                            :title="`Filtrer sur ${display(row.value)}`"
                        >
                            {{ display(row.value) }}
                        </Link>
                        <span v-else class="relative block truncate px-2">{{ display(row.value) }}</span>
                    </td>
                    <td v-for="column in columns" :key="column" class="py-1.5 pl-3 text-right tabular-nums">
                        {{ formatNumber(row[column]) }}
                    </td>
                </tr>
            </tbody>
        </table>
    </AppCard>
</template>
