<script setup lang="ts">
defineProps<{ outages: string[]; maintenance: string[] }>();
</script>

<template>
    <p v-for="line in outages" :key="line" class="mt-1 text-destructive">{{ line }}</p>
    <p v-for="line in maintenance" :key="line" class="mt-1 text-muted-foreground">{{ line }}</p>
</template>
