<script setup lang="ts">
defineProps<{ title: string; description?: string; tone?: 'default' | 'danger' }>();
</script>

<template>
    <section class="grid gap-x-10 gap-y-4 border-t pt-8 first:border-t-0 first:pt-0 md:grid-cols-[15rem_1fr]">
        <div class="space-y-1">
            <h2 :class="['text-sm font-semibold', tone === 'danger' && 'text-destructive']">{{ title }}</h2>
            <p v-if="description" class="text-sm text-muted-foreground">{{ description }}</p>
        </div>
        <div class="min-w-0">
            <slot />
        </div>
    </section>
</template>
