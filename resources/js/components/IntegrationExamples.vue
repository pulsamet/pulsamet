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
    <Tabs v-model="selectedKey" class="gap-4">
        <TabsList
            class="h-auto! w-full flex-wrap justify-start gap-2 bg-transparent p-0"
            aria-label="Exemples d'intégration"
        >
            <TabsTrigger
                v-for="example in examples"
                :key="example.key"
                :value="example.key"
                class="h-auto flex-none rounded-full border-border px-3 py-1 hover:bg-muted data-active:border-primary/40 data-active:bg-primary/10 data-active:text-primary group-data-[variant=default]/tabs-list:data-active:shadow-none dark:data-active:border-primary/40 dark:data-active:bg-primary/15 dark:data-active:text-primary"
            >
                {{ example.label }}
            </TabsTrigger>
        </TabsList>
        <TabsContent v-for="example in examples" :key="example.key" :value="example.key" class="space-y-3">
            <p class="text-sm text-muted-foreground">{{ example.description }}</p>
            <CodeBlock :code="example.code" />
        </TabsContent>
    </Tabs>
</template>
