<script setup lang="ts">
defineProps<{
    sections: { title: string; items: string[] }[];
}>();

type Segment = { text: string; style: 'plain' | 'strong' | 'code' };

const segments = (item: string): Segment[] =>
    item
        .split(/(\*\*[^*]+\*\*|`[^`]+`)/)
        .filter((part) => part !== '')
        .map((part) => {
            if (part.startsWith('**') && part.endsWith('**')) {
                return { text: part.slice(2, -2), style: 'strong' };
            }
            if (part.startsWith('`') && part.endsWith('`')) {
                return { text: part.slice(1, -1), style: 'code' };
            }

            return { text: part, style: 'plain' };
        });
</script>

<template>
    <div class="space-y-4">
        <div v-for="section in sections" :key="section.title">
            <h3 class="text-sm font-medium text-muted-foreground">{{ section.title }}</h3>
            <ul class="mt-1.5 list-disc space-y-1 pl-5 text-sm marker:text-muted-foreground">
                <li v-for="(item, index) in section.items" :key="index">
                    <template v-for="(segment, part) in segments(item)" :key="part">
                        <strong v-if="segment.style === 'strong'" class="font-semibold">{{ segment.text }}</strong>
                        <code
                            v-else-if="segment.style === 'code'"
                            class="rounded bg-muted px-1 py-0.5 font-mono text-xs"
                            >{{ segment.text }}</code
                        >
                        <template v-else>{{ segment.text }}</template>
                    </template>
                </li>
            </ul>
        </div>
    </div>
</template>
