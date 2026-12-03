<script setup lang="ts">
defineProps<{ title: string; description?: string }>();
</script>

<template>
    <div class="rounded-xl border border-dashed px-6 py-12 text-center">
        <p class="font-medium">{{ title }}</p>
        <p v-if="description" class="mt-1 text-sm text-muted-foreground">{{ description }}</p>
        <div v-if="$slots.default" class="mt-6 flex justify-center">
            <slot />
        </div>
    </div>
</template>
