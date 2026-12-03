<script setup lang="ts">
import CodeBlock from '@/components/CodeBlock.vue';
import { Tabs, TabsContent, TabsList, TabsTrigger } from '@/components/ui/tabs';
import { integrationExamples } from '@/lib/integration-examples';
import { computed, ref } from 'vue';

const props = defineProps<{ snippet: string; engagementEvents: string }>();

const examples = computed(() => integrationExamples(props.snippet, props.engagementEvents));
const selectedKey = ref('event');
</script>

<template>
    <Tabs v-model="selectedKey">
        <TabsList class="h-auto! flex-wrap justify-start" aria-label="Exemples d'intégration">
            <TabsTrigger v-for="example in examples" :key="example.key" :value="example.key">
                {{ example.label }}
            </TabsTrigger>
        </TabsList>
        <TabsContent v-for="example in examples" :key="example.key" :value="example.key" class="space-y-3">
            <p class="text-sm text-muted-foreground">{{ example.description }}</p>
            <CodeBlock :code="example.code" />
        </TabsContent>
    </Tabs>
</template>
