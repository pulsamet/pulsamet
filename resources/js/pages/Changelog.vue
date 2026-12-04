<script setup lang="ts">
import { Badge } from '@/components/ui/badge';
import AppLayout from '@/layouts/AppLayout.vue';
import { formatDate } from '@/lib/format';

defineOptions({ layout: AppLayout });

type Release = {
    version: string;
    date: string | null;
    sections: { title: string; items: string[] }[];
};

defineProps<{
    current: string;
    releases: Release[];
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
    <header class="space-y-1">
        <h1 class="text-xl font-semibold tracking-tight">Nouveautés</h1>
        <p class="text-sm text-muted-foreground">
            Ce qui a changé à chaque version de Pulsamet. Cette instance tourne en version {{ current }}.
        </p>
    </header>

    <p
        v-if="!releases.length"
        class="rounded-xl border border-dashed px-6 py-16 text-center text-sm text-muted-foreground"
    >
        Aucune version décrite pour l'instant.
    </p>

    <section
        v-for="release in releases"
        :key="release.version"
        class="rounded-xl border bg-card px-5 py-4"
        :aria-labelledby="`release-${release.version}`"
    >
        <div class="flex flex-wrap items-baseline gap-x-3 gap-y-1">
            <h2 :id="`release-${release.version}`" class="text-base font-semibold tabular-nums">
                Version {{ release.version }}
            </h2>
            <time v-if="release.date" :datetime="release.date" class="text-sm text-muted-foreground">
                {{ formatDate(release.date) }}
            </time>
            <Badge v-if="release.version === current" variant="secondary">Version installée</Badge>
        </div>

        <div class="mt-3 space-y-4">
            <div v-for="section in release.sections" :key="section.title">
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
    </section>
</template>
