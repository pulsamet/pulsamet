<script setup lang="ts">
import { Button } from '@/components/ui/button';
import {
    Combobox,
    ComboboxAnchor,
    ComboboxEmpty,
    ComboboxInput,
    ComboboxItem,
    ComboboxItemIndicator,
    ComboboxList,
    ComboboxTrigger,
    ComboboxViewport,
} from '@/components/ui/combobox';
import { Field, FieldError, FieldLabel } from '@/components/ui/field';
import { CheckIcon, ChevronsUpDownIcon } from '@lucide/vue';
import type { AcceptableValue } from 'reka-ui';
import { computed, ref } from 'vue';

const props = defineProps<{ label: string; name: string; options: string[]; defaultValue: string; error?: string }>();

const emit = defineEmits<{ select: [timezone: string] }>();

const selected = ref(props.defaultValue);
const searchTerm = ref('');

const normalize = (value: string) =>
    value
        .normalize('NFD')
        .replace(/\p{Diacritic}/gu, '')
        .replace(/_/g, ' ')
        .toLowerCase()
        .trim();

const offsetOf = (timeZone: string) => {
    const part = new Intl.DateTimeFormat('en', { timeZone, timeZoneName: 'longOffset' })
        .formatToParts(new Date())
        .find((p) => p.type === 'timeZoneName');
    const offset = part?.value.replace('GMT', '') ?? '';

    return `UTC${offset || '+00:00'}`;
};

const zones = computed(() => props.options.map((name) => ({ name, offset: offsetOf(name), search: normalize(name) })));

const filtered = computed(() => {
    const query = normalize(searchTerm.value);

    return query ? zones.value.filter((zone) => zone.search.includes(query)) : zones.value;
});

const selectedOffset = computed(() => zones.value.find((zone) => zone.name === selected.value)?.offset);

const select = (value: AcceptableValue) => {
    if (typeof value === 'string') {
        selected.value = value;
        emit('select', value);
    }
};
</script>

<template>
    <Field :data-invalid="error ? true : undefined">
        <FieldLabel :for="name">{{ label }}</FieldLabel>

        <input type="hidden" :name="name" :value="selected" />
        <Combobox :model-value="selected" ignore-filter @update:model-value="select" @update:open="searchTerm = ''">
            <ComboboxAnchor as-child>
                <ComboboxTrigger as-child>
                    <Button
                        :id="name"
                        type="button"
                        variant="outline"
                        class="w-full justify-between font-normal"
                        :aria-invalid="error ? true : undefined"
                    >
                        <span class="truncate">{{ selected }}</span>
                        <span class="ml-auto flex items-center gap-2 text-muted-foreground">
                            <span v-if="selectedOffset" class="text-xs">{{ selectedOffset }}</span>
                            <ChevronsUpDownIcon class="size-4 shrink-0 opacity-50" />
                        </span>
                    </Button>
                </ComboboxTrigger>
            </ComboboxAnchor>

            <ComboboxList>
                <ComboboxInput
                    v-model="searchTerm"
                    :display-value="() => searchTerm"
                    placeholder="Rechercher un fuseau horaire..."
                />
                <ComboboxEmpty>Aucun fuseau horaire trouvé.</ComboboxEmpty>
                <ComboboxViewport>
                    <ComboboxItem v-for="zone in filtered" :key="zone.name" :value="zone.name">
                        <span class="truncate">{{ zone.name }}</span>
                        <span class="ml-auto text-xs text-muted-foreground">{{ zone.offset }}</span>
                        <ComboboxItemIndicator>
                            <CheckIcon class="size-4" />
                        </ComboboxItemIndicator>
                    </ComboboxItem>
                </ComboboxViewport>
            </ComboboxList>
        </Combobox>

        <FieldError v-if="error">{{ error }}</FieldError>
    </Field>
</template>
