<script setup lang="ts">
import { Link, usePage } from '@inertiajs/vue3';
import { computed } from 'vue';
import PageAddress from '@/components/PageAddress.vue';
import { countryName, formatNumber } from '@/lib/format';
import { pageAddress, urlWith } from '@/lib/url';
import type { FilterKey, Metric, RankedRow } from '@/types/dashboard';

const props = withDefaults(
    defineProps<{
        title: string;
        label: string;
        rows: RankedRow[];
        format?: 'text' | 'country' | 'source' | 'page' | 'address';
        filterKey?: FilterKey;
        columns?: Metric[];
    }>(),
    { format: 'text', filterKey: undefined, columns: () => ['visitors'] },
);

const page = usePage();

const columnLabels: Record<Metric, string> = {
    visitors: 'Visiteurs',
    visits: 'Sessions',
    pageviews: 'Pages vues',
};

const maximum = computed(() => Math.max(1, ...props.rows.map((row) => row[props.columns[0] ?? 'visitors'])));

function splitAddress(address: string): { path: string; query: string } {
    const [path = '', query = ''] = address.split('?');

    return { path, query };
}

function display(value: string): string {
    switch (props.format) {
        case 'country':
            return countryName(value);
        case 'source':
            return value === '' ? 'Direct' : value;
        case 'page':
            return value;
        case 'address': {
            const { path, query } = splitAddress(value);

            return pageAddress(path, query);
        }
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
    <section class="flex flex-col rounded-xl border bg-card" :aria-label="title">
        <h2 class="px-5 pt-4 pb-1 text-sm font-semibold">{{ title }}</h2>

        <p v-if="!rows.length" class="flex flex-1 items-center justify-center px-5 py-10 text-sm text-muted-foreground">
            Aucune donnée sur cette période.
        </p>

        <div v-else class="mb-3 max-h-100 overflow-y-auto overscroll-contain">
            <table class="w-full text-sm">
                <thead class="sticky top-0 z-10 bg-card">
                    <tr class="text-xs text-muted-foreground">
                        <th scope="col" class="py-2 pl-5 text-left font-normal">{{ label }}</th>
                        <th
                            v-for="(column, index) in columns"
                            :key="column"
                            scope="col"
                            :class="[
                                'pl-6 text-right font-normal whitespace-nowrap',
                                index === columns.length - 1 && 'pr-5',
                            ]"
                        >
                            {{ columnLabels[column] }}
                        </th>
                    </tr>
                </thead>
                <tbody>
                    <tr v-for="row in rows" :key="row.value" class="group">
                        <td class="w-full max-w-0 py-0.5 pl-3">
                            <div class="relative flex h-8 items-center rounded-md">
                                <span
                                    class="absolute inset-y-0 left-0 rounded-md bg-primary/10 transition-colors group-hover:bg-primary/15"
                                    :style="{ width: width(row) }"
                                    aria-hidden="true"
                                />
                                <Link
                                    v-if="href(row)"
                                    :href="href(row) ?? ''"
                                    preserve-scroll
                                    class="relative truncate px-2 hover:underline hover:underline-offset-2"
                                    :title="`Filtrer sur ${display(row.value)}`"
                                >
                                    {{ display(row.value) }}
                                </Link>
                                <span v-else class="relative truncate px-2" :title="display(row.value)">
                                    <PageAddress v-if="format === 'address'" v-bind="splitAddress(row.value)" />
                                    <template v-else>{{ display(row.value) }}</template>
                                </span>
                            </div>
                        </td>
                        <td
                            v-for="(column, index) in columns"
                            :key="column"
                            :class="[
                                'pl-6 text-right whitespace-nowrap tabular-nums',
                                index === columns.length - 1 && 'pr-5',
                                index === 0 ? 'font-medium' : 'text-muted-foreground',
                            ]"
                        >
                            {{ formatNumber(row[column]) }}
                        </td>
                    </tr>
                </tbody>
            </table>
        </div>
    </section>
</template>
