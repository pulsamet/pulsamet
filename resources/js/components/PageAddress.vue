<script setup lang="ts">
import { computed } from 'vue';
import { queryEntries } from '@/lib/url';

const props = defineProps<{ path: string; query: string }>();

const details = computed(() =>
    queryEntries(props.query)
        .map(({ key, value }) => (value ? `${key} : ${value}` : key))
        .join(', '),
);
</script>

<template>
    <span
        >{{ path
        }}<span v-if="details" class="ml-2 text-xs font-normal text-muted-foreground">{{ details }}</span></span
    >
</template>
