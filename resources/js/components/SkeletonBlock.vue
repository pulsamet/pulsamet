<script setup lang="ts">
import { Skeleton } from '@/components/ui/skeleton';

withDefaults(defineProps<{ height?: string }>(), { height: 'h-32' });
</script>

<template>
    <Skeleton :class="['rounded-xl', height]" aria-hidden="true" />
</template>
