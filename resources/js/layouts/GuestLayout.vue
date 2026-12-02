<script setup lang="ts">
import { usePage } from '@inertiajs/vue3';
import type { SharedProps } from '../types';

const page = usePage<SharedProps>();
</script>

<template>
    <div class="flex min-h-screen flex-col items-center justify-center px-4 py-12">
        <div class="w-full max-w-md">
            <p class="mb-8 flex items-center justify-center gap-2 text-lg font-semibold tracking-tight">
                <span class="size-3 rounded-full bg-accent" aria-hidden="true" />
                Pulsamet
            </p>

            <p
                v-if="page.props.status"
                class="mb-4 rounded-lg border border-success/30 bg-success/10 px-4 py-3 text-sm text-success"
                role="status"
            >
                {{ page.props.status }}
            </p>

            <div class="rounded-xl border border-border bg-surface p-6 sm:p-8">
                <slot />
            </div>
        </div>
    </div>
</template>
