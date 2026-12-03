<script setup lang="ts">
import { Button } from '@/components/ui/button';
import { Check, Copy } from '@lucide/vue';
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
            class="rounded-lg border bg-background p-4 pr-24 font-mono text-xs leading-relaxed break-all whitespace-pre-wrap"
        ><code>{{ code }}</code></pre>
        <Button type="button" variant="outline" size="xs" class="absolute top-2 right-2" @click="copy">
            <component :is="copied ? Check : Copy" />
            {{ copied ? 'Copié' : 'Copier' }}
        </Button>
    </div>
</template>
