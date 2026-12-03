<script setup lang="ts">
import { Link, router, usePage } from '@inertiajs/vue3';
import { X } from '@lucide/vue';
import { computed } from 'vue';
import { Input } from '@/components/ui/input';
import { NativeSelect, NativeSelectOption } from '@/components/ui/native-select';
import { countryName, formatDate } from '@/lib/format';
import { urlWith } from '@/lib/url';
import type { DashboardFilters, DashboardPeriod, DashboardSite, FilterKey, PeriodKey } from '@/types/dashboard';

const props = defineProps<{
    site: DashboardSite;
    title: string;
    period?: DashboardPeriod;
    filters?: DashboardFilters;
}>();

const page = usePage();

const periods: { key: PeriodKey; label: string }[] = [
    { key: 'today', label: "Aujourd'hui" },
    { key: 'yesterday', label: 'Hier' },
    { key: '7d', label: '7 derniers jours' },
    { key: '30d', label: '30 derniers jours' },
    { key: 'month', label: 'Ce mois-ci' },
    { key: 'last_month', label: 'Mois dernier' },
    { key: '12m', label: '12 derniers mois' },
    { key: 'custom', label: 'Personnalisée' },
];

const filterLabels: Record<FilterKey, string> = {
    page: 'Page',
    source: 'Source',
    country: 'Pays',
    device: 'Appareil',
    browser: 'Navigateur',
    browser_version: 'Version',
    os: 'Système',
    utm_source: 'Source UTM',
    utm_medium: 'Medium UTM',
    utm_campaign: 'Campagne UTM',
    utm_term: 'Terme UTM',
    utm_content: 'Contenu UTM',
};

const chips = computed(() =>
    (Object.keys(filterLabels) as FilterKey[]).flatMap((key) => {
        const value = props.filters?.[key];

        if (value === null || value === undefined) {
            return [];
        }

        return [
            {
                key,
                text: `${filterLabels[key]} : ${key === 'country' ? countryName(value) : value}`,
                href: urlWith(page.url, { [key]: null, offset: null }),
            },
        ];
    }),
);

const range = computed(() => {
    if (!props.period) {
        return '';
    }

    const { from, to } = props.period;

    return from === to ? formatDate(from) : `Du ${formatDate(from)} au ${formatDate(to)}`;
});

function visit(changes: Record<string, string | null>) {
    router.get(urlWith(page.url, { ...changes, offset: null }), {}, { preserveScroll: true });
}

function selectPeriod(key: PeriodKey) {
    if (key === 'custom' && props.period) {
        visit({ period: key, from: props.period.from, to: props.period.to });
    } else {
        visit({ period: key, from: null, to: null });
    }
}

function selectDate(name: 'from' | 'to', event: Event) {
    const value = (event.target as HTMLInputElement).value;

    if (value && props.period) {
        visit({ period: 'custom', from: props.period.from, to: props.period.to, [name]: value });
    }
}
</script>

<template>
    <header class="space-y-4">
        <div class="flex flex-wrap items-center justify-between gap-x-6 gap-y-3">
            <div class="min-w-0">
                <h1 class="text-xl font-semibold tracking-tight">{{ title }}</h1>
                <p v-if="range" class="text-sm text-muted-foreground">{{ range }}</p>
            </div>

            <div v-if="period" class="flex flex-wrap items-center gap-2">
                <template v-if="period.key === 'custom'">
                    <label class="sr-only" for="period-from">Du</label>
                    <Input
                        id="period-from"
                        type="date"
                        :model-value="period.from"
                        class="w-auto"
                        @change="selectDate('from', $event)"
                    />
                    <label class="sr-only" for="period-to">Au</label>
                    <Input
                        id="period-to"
                        type="date"
                        :model-value="period.to"
                        class="w-auto"
                        @change="selectDate('to', $event)"
                    />
                </template>
                <label class="sr-only" for="period-select">Période</label>
                <NativeSelect
                    id="period-select"
                    class="min-w-44"
                    :model-value="period.key"
                    @update:model-value="selectPeriod($event as PeriodKey)"
                >
                    <NativeSelectOption v-for="item in periods" :key="item.key" :value="item.key">
                        {{ item.label }}
                    </NativeSelectOption>
                </NativeSelect>
            </div>
        </div>

        <ul v-if="chips.length" class="flex flex-wrap gap-2" aria-label="Filtres actifs">
            <li v-for="chip in chips" :key="chip.key">
                <Link
                    :href="chip.href"
                    preserve-scroll
                    class="inline-flex h-7 items-center gap-1.5 rounded-full bg-primary/10 pr-2 pl-3 text-xs font-medium text-primary transition-colors hover:bg-primary/15"
                    :aria-label="`Retirer le filtre ${chip.text}`"
                >
                    {{ chip.text }}
                    <X class="size-3.5" aria-hidden="true" />
                </Link>
            </li>
        </ul>
    </header>
</template>
