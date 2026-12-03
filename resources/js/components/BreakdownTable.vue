<script setup lang="ts">
import { Link, usePage } from '@inertiajs/vue3';
import { computed } from 'vue';
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/table';
import { countryName, formatNumber } from '@/lib/format';
import { urlWith } from '@/lib/url';
import type { FilterKey, Metric, RankedRow } from '@/types/dashboard';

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
    <Card>
        <CardHeader>
            <CardTitle>{{ title }}</CardTitle>
        </CardHeader>
        <CardContent>
            <p v-if="!rows.length" class="py-8 text-center text-sm text-muted-foreground">
                Aucune donnée sur cette période.
            </p>

            <Table v-else>
                <TableHeader>
                    <TableRow class="hover:bg-transparent">
                        <TableHead>{{ label }}</TableHead>
                        <TableHead v-for="column in columns" :key="column" class="text-right">
                            {{ columnLabels[column] }}
                        </TableHead>
                    </TableRow>
                </TableHeader>
                <TableBody>
                    <TableRow v-for="row in rows" :key="row.value">
                        <TableCell class="relative w-full max-w-0">
                            <span
                                class="absolute inset-y-1 left-0 rounded bg-primary/10"
                                :style="{ width: width(row) }"
                                aria-hidden="true"
                            />
                            <Link
                                v-if="href(row)"
                                :href="href(row) ?? ''"
                                preserve-scroll
                                class="relative block truncate px-1 hover:text-primary"
                                :title="`Filtrer sur ${display(row.value)}`"
                            >
                                {{ display(row.value) }}
                            </Link>
                            <span v-else class="relative block truncate px-1">{{ display(row.value) }}</span>
                        </TableCell>
                        <TableCell v-for="column in columns" :key="column" class="text-right tabular-nums">
                            {{ formatNumber(row[column]) }}
                        </TableCell>
                    </TableRow>
                </TableBody>
            </Table>
        </CardContent>
    </Card>
</template>
