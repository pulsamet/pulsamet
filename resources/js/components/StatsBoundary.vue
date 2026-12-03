<script setup lang="ts" generic="T extends object">
import { Deferred } from '@inertiajs/vue3';
import SkeletonBlock from '@/components/SkeletonBlock.vue';
import UnavailableNotice from '@/components/UnavailableNotice.vue';
import type { Unavailable } from '@/types/dashboard';

defineProps<{ name: string; value: T | Unavailable | undefined }>();

defineSlots<{ default(props: { data: T }): unknown }>();

function isUnavailable(value: T | Unavailable): value is Unavailable {
    return 'unavailable' in value;
}
</script>

<template>
    <Deferred :data="name">
        <template #fallback>
            <div class="space-y-6" role="status" aria-label="Chargement des statistiques">
                <div class="grid grid-cols-2 gap-4 lg:grid-cols-5">
                    <SkeletonBlock v-for="index in 5" :key="index" height="h-24" />
                </div>
                <SkeletonBlock height="h-72" />
                <div class="grid gap-6 md:grid-cols-2">
                    <SkeletonBlock height="h-64" />
                    <SkeletonBlock height="h-64" />
                </div>
            </div>
        </template>

        <UnavailableNotice v-if="value && isUnavailable(value)" />
        <slot v-else-if="value" :data="value" />
    </Deferred>
</template>
