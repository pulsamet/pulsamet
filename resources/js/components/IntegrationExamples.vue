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
        <TabsList
            variant="line"
            class="h-auto! w-full flex-wrap justify-start gap-x-1 border-b pb-1"
            aria-label="Exemples d'intégration"
        >
            <TabsTrigger v-for="example in examples" :key="example.key" :value="example.key" class="flex-none">
                {{ example.label }}
            </TabsTrigger>
        </TabsList>
        <TabsContent v-for="example in examples" :key="example.key" :value="example.key" class="space-y-3">
            <p class="text-sm text-muted-foreground">{{ example.description }}</p>
            <CodeBlock :code="example.code" />
        </TabsContent>
    </Tabs>
</template>
