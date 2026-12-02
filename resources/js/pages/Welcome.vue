<script setup lang="ts">
import laravel from '../../images/laravel.svg';
import Terrain from '../welcome/Terrain.vue';

defineProps<{
    laravelVersion: string;
}>();

const docs = 'https://laravel.com/rust/docs';
</script>

<template>
    <div
        class="relative flex min-h-screen flex-col items-center justify-center overflow-hidden bg-white text-[#706f6c]"
    >
        <Terrain />

        <footer class="absolute inset-x-0 bottom-6 flex items-center justify-center gap-4">
            <img
                :src="laravel"
                alt="Laravel"
                :title="`Laravel for Rust v${laravelVersion}`"
                class="h-6 w-auto opacity-65"
            />
            <a
                :href="docs"
                target="_blank"
                class="font-medium text-zinc-450 underline decoration-zinc-500/30 underline-offset-4 transition hover:decoration-zinc-500 text-[11px]"
            >
                Documentation
            </a>
        </footer>
    </div>
</template>
