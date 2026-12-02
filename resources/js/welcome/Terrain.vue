<script setup lang="ts">
import { onMounted, onUnmounted, ref, useTemplateRef } from 'vue';

import sky from '../../images/sky.webp';

const canvas = useTemplateRef<HTMLCanvasElement>('canvas');
const rendering = ref(false);

let stop: (() => void) | undefined;
let unmounted = false;

onMounted(() => {
    import('./terrain')
        .then(({ renderTerrain }) => renderTerrain(canvas.value!))
        .then((dispose) => {
            if (unmounted) return dispose();
            stop = dispose;
            rendering.value = true;
        })
        .catch(() => undefined);
});

onUnmounted(() => {
    unmounted = true;
    stop?.();
});
</script>

<template>
    <div
        v-if="!rendering"
        class="absolute inset-0 bg-cover bg-top bg-no-repeat opacity-20"
        :style="{ backgroundImage: `url(${sky})` }"
    />
    <canvas ref="canvas" aria-hidden="true" class="pointer-events-none absolute inset-0 size-full" />
</template>
