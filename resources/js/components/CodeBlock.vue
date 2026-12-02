<script setup lang="ts">
import { ref } from 'vue';

const props = defineProps<{ code: string }>();

const copied = ref(false);

async function copy() {
    await navigator.clipboard.writeText(props.code);
    copied.value = true;
    setTimeout(() => (copied.value = false), 2000);
}
</script>

<template>
    <div class="relative">
        <pre
            class="rounded-lg border border-border bg-background p-4 pr-20 font-mono text-xs leading-relaxed break-all whitespace-pre-wrap"
        ><code>{{ code }}</code></pre>
        <button
            type="button"
            class="absolute top-2 right-2 rounded-md border border-border bg-surface px-2 py-1 text-xs text-muted transition hover:text-foreground focus:outline-none focus-visible:ring-2 focus-visible:ring-accent"
            @click="copy"
        >
            {{ copied ? 'Copié' : 'Copier' }}
        </button>
    </div>
</template>
