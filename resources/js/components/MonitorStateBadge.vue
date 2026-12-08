<script setup lang="ts">
import { stateMeta } from '@/lib/monitoring';
import type { DisplayState } from '@/types/monitoring';

defineProps<{ state: DisplayState }>();
</script>

<template>
    <span class="inline-flex items-center gap-2 text-sm font-medium whitespace-nowrap">
        <span :class="['size-2 rounded-full', stateMeta[state].dot]" aria-hidden="true" />
        <span :class="stateMeta[state].text">{{ stateMeta[state].label }}</span>
    </span>
</template>
