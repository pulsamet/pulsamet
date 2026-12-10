<script setup lang="ts">
defineProps<{ outages: boolean; maintenance: boolean }>();
</script>

<template>
    <span v-if="outages" class="flex items-center gap-1.5"><span class="h-3 w-3 bg-destructive/15" />Panne</span>
    <span v-if="maintenance" class="flex items-center gap-1.5"
        ><span class="h-3 w-3 bg-muted-foreground/15" />Maintenance</span
    >
</template>
