<script setup lang="ts">
import { Link, usePage } from '@inertiajs/vue3';
import {
    Combobox,
    ComboboxAnchor,
    ComboboxEmpty,
    ComboboxInput,
    ComboboxItem,
    ComboboxItemIndicator,
    ComboboxList,
    ComboboxSeparator,
    ComboboxTrigger,
    ComboboxViewport,
} from '@/components/ui/combobox';
import MonitoringDot from '@/components/MonitoringDot.vue';
import type { SharedProps, SiteSummary } from '@/types';
import { CheckIcon, ChevronsUpDownIcon, Plus } from '@lucide/vue';
import type { AcceptableValue } from 'reka-ui';
import { computed, ref } from 'vue';

const props = defineProps<{ sites: SiteSummary[]; current: SiteSummary | undefined }>();
const emit = defineEmits<{ select: [id: number] }>();

const page = usePage<SharedProps>();
const searchTerm = ref('');
const missingFavicons = ref(new Set<number>());

const normalize = (value: string) =>
    value
        .normalize('NFD')
        .replace(/\p{Diacritic}/gu, '')
        .toLowerCase()
        .trim();

const filtered = computed(() => {
    const query = normalize(searchTerm.value);

    return query ? props.sites.filter((site) => normalize(`${site.name} ${site.domain}`).includes(query)) : props.sites;
});

function faviconUrl(site: SiteSummary): string | null {
    return missingFavicons.value.has(site.id) ? null : `https://${site.domain}/favicon.ico`;
}

function forgetFavicon(site: SiteSummary) {
    missingFavicons.value = new Set(missingFavicons.value).add(site.id);
}

function select(value: AcceptableValue) {
    if (typeof value === 'number' && value !== props.current?.id) {
        emit('select', value);
    }
}
</script>

<template>
    <Combobox :model-value="current?.id" ignore-filter @update:model-value="select" @update:open="searchTerm = ''">
        <ComboboxAnchor as-child>
            <ComboboxTrigger
                class="flex w-full items-center gap-2.5 rounded-lg border bg-background px-2.5 py-1.5 text-left transition-colors hover:bg-muted focus-visible:ring-3 focus-visible:ring-ring/50 focus-visible:outline-none dark:bg-input/30 dark:hover:bg-input/50"
                aria-label="Changer de site"
            >
                <img
                    v-if="current && faviconUrl(current)"
                    :src="faviconUrl(current)!"
                    alt=""
                    class="size-5 shrink-0 rounded-sm"
                    @error="forgetFavicon(current)"
                />
                <span class="min-w-0 flex-1 leading-tight">
                    <span class="flex items-center gap-1.5">
                        <span class="truncate text-sm font-medium">{{ current?.name ?? 'Aucun site' }}</span>
                        <MonitoringDot v-if="current" :site="current" />
                    </span>
                    <span class="block truncate text-xs text-muted-foreground">{{ current?.domain }}</span>
                </span>
                <ChevronsUpDownIcon class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" />
            </ComboboxTrigger>
        </ComboboxAnchor>

        <ComboboxList class="max-h-80">
            <ComboboxInput
                v-if="sites.length > 5"
                v-model="searchTerm"
                :display-value="() => searchTerm"
                placeholder="Rechercher un site..."
            />
            <ComboboxEmpty>Aucun site trouvé.</ComboboxEmpty>
            <ComboboxViewport>
                <ComboboxItem v-for="site in filtered" :key="site.id" :value="site.id" class="gap-2.5">
                    <img
                        v-if="faviconUrl(site)"
                        :src="faviconUrl(site)!"
                        alt=""
                        class="size-4 shrink-0 rounded-sm"
                        @error="forgetFavicon(site)"
                    />
                    <span v-else class="size-4 shrink-0" aria-hidden="true" />
                    <span class="min-w-0 flex-1 leading-tight">
                        <span class="flex items-center gap-1.5">
                            <span class="truncate">{{ site.name }}</span>
                            <MonitoringDot :site="site" />
                        </span>
                        <span class="block truncate text-xs text-muted-foreground">{{ site.domain }}</span>
                    </span>
                    <ComboboxItemIndicator>
                        <CheckIcon class="size-4" />
                    </ComboboxItemIndicator>
                </ComboboxItem>
            </ComboboxViewport>
            <ComboboxSeparator v-if="page.props.auth.user?.isAdmin" />
            <Link
                v-if="page.props.auth.user?.isAdmin"
                href="/sites/create"
                class="m-1 flex items-center gap-2 rounded-md px-2 py-1.5 text-sm text-muted-foreground hover:bg-muted hover:text-foreground"
            >
                <Plus class="size-4" aria-hidden="true" />
                Ajouter un site
            </Link>
        </ComboboxList>
    </Combobox>
</template>
