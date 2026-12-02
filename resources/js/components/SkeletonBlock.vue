<script setup lang="ts">
withDefaults(defineProps<{ height?: string }>(), { height: 'h-32' });
</script>

<template>
    <div :class="['animate-pulse rounded-xl border border-border bg-surface', height]" aria-hidden="true" />
</template>
