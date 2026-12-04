<script setup lang="ts">
import { Button } from '@/components/ui/button';
import { Check, Copy, X } from '@lucide/vue';
import { computed, ref } from 'vue';

const props = defineProps<{ text: string; label: string }>();

const state = ref<'idle' | 'copied' | 'refused'>('idle');

const feedback = computed(() =>
    state.value === 'copied' ? 'Copié' : state.value === 'refused' ? 'Copie refusée par le navigateur' : props.label,
);

async function copy() {
    try {
        await navigator.clipboard.writeText(props.text);
        state.value = 'copied';
    } catch {
        state.value = 'refused';
    }
    setTimeout(() => (state.value = 'idle'), 2000);
}
</script>

<template>
    <Button
        type="button"
        variant="ghost"
        size="icon-xs"
        class="shrink-0 text-muted-foreground"
        :aria-label="feedback"
        :title="feedback"
        @click="copy"
    >
        <component :is="state === 'copied' ? Check : state === 'refused' ? X : Copy" />
    </Button>
</template>
