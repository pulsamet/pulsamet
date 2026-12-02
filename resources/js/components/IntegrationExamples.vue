<script setup lang="ts">
import { computed, ref } from 'vue';
import { integrationExamples } from '../lib/integration-examples';
import CodeBlock from './CodeBlock.vue';

const props = defineProps<{ snippet: string; engagementEvents: string }>();

const examples = computed(() => integrationExamples(props.snippet, props.engagementEvents));
const selectedKey = ref('event');
const selected = computed(
    () => examples.value.find((example) => example.key === selectedKey.value) ?? examples.value[0],
);
</script>

<template>
    <div>
        <div class="mb-4 flex flex-wrap gap-2" role="tablist" aria-label="Exemples d'intégration">
            <button
                v-for="example in examples"
                :key="example.key"
                type="button"
                role="tab"
                :aria-selected="example.key === selectedKey"
                class="rounded-full px-3 py-1 text-xs font-medium transition focus:outline-none focus-visible:ring-2 focus-visible:ring-accent"
                :class="
                    example.key === selectedKey
                        ? 'bg-accent/15 text-foreground ring-1 ring-accent/50'
                        : 'text-muted hover:text-foreground'
                "
                @click="selectedKey = example.key"
            >
                {{ example.label }}
            </button>
        </div>
        <div role="tabpanel">
            <p class="mb-3 text-sm text-muted">{{ selected.description }}</p>
            <CodeBlock :code="selected.code" />
        </div>
    </div>
</template>
