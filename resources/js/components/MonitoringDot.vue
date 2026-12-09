<script setup lang="ts">
import type { SiteSummary } from '@/types';

defineProps<{ site: SiteSummary }>();
</script>

<template>
    <template v-if="site.monitoring">
        <span
            class="size-2 shrink-0 rounded-full"
            :class="site.monitoring === 'down' ? 'bg-destructive' : 'bg-success'"
            aria-hidden="true"
        />
        <span class="sr-only">{{ site.monitoring === 'down' ? 'Moniteur en panne' : 'Moniteurs opérationnels' }}</span>
    </template>
</template>
