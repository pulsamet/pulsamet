<script setup lang="ts">
defineProps<{ entries: { key: string; value: string }[] }>();
</script>

<template>
    <dl class="flex flex-wrap gap-1.5">
        <div
            v-for="(entry, index) in entries"
            :key="`${index}-${entry.key}`"
            class="flex max-w-full rounded-md bg-card text-xs ring-1 ring-border"
        >
            <dt class="shrink-0 px-1.5 py-0.5 text-muted-foreground">{{ entry.key }}</dt>
            <dd v-if="entry.value" class="min-w-0 border-l px-1.5 py-0.5 break-words">{{ entry.value }}</dd>
        </div>
    </dl>
</template>
