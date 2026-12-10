<script setup lang="ts">
import { Alert, AlertDescription } from '@/components/ui/alert';
import { Button } from '@/components/ui/button';
import type { SiteChecklist } from '@/types';
import { Link } from '@inertiajs/vue3';
import { Check, ChevronDown, Circle, Info } from '@lucide/vue';
import { ref } from 'vue';

const props = defineProps<{ checklist: SiteChecklist }>();

const complete = props.checklist.done === props.checklist.total;
const open = ref(!complete);

const hints: Record<string, string> = {
    cloudflare: 'Votre site passe par Cloudflare : connectez-le pour voir ses statistiques.',
};
</script>

<template>
    <section class="space-y-3 rounded-xl border p-4">
        <button
            type="button"
            class="flex w-full items-center justify-between gap-3 text-left"
            :aria-expanded="open"
            @click="open = !open"
        >
            <span class="flex items-center gap-2 text-sm font-semibold">
                <Check v-if="complete" class="size-4 text-success" aria-hidden="true" />
                {{ complete ? 'Configuration complète' : `Configuration : ${checklist.done}/${checklist.total}` }}
            </span>
            <ChevronDown :class="['size-4 text-muted-foreground transition-transform', open && 'rotate-180']" />
        </button>

        <ul v-if="open" class="divide-y">
            <li
                v-for="item in checklist.items"
                :key="item.key"
                class="flex flex-wrap items-center justify-between gap-x-4 gap-y-1 py-2"
            >
                <div class="flex min-w-0 items-start gap-2 text-sm">
                    <Check v-if="item.done" class="mt-0.5 size-4 shrink-0 text-success" aria-hidden="true" />
                    <Circle v-else class="mt-0.5 size-4 shrink-0 text-muted-foreground" aria-hidden="true" />
                    <div>
                        <p :class="item.done && 'text-muted-foreground'">{{ item.label }}</p>
                        <p v-if="!item.done && hints[item.key]" class="text-xs text-muted-foreground">
                            {{ hints[item.key] }}
                        </p>
                    </div>
                </div>
                <Button v-if="!item.done" as-child variant="outline" size="sm">
                    <Link :href="item.href">{{ item.action }}</Link>
                </Button>
            </li>
        </ul>

        <Alert v-if="open && checklist.cloudflareMonitors.length" class="border-chart-3/40">
            <Info />
            <AlertDescription>
                <p>
                    {{
                        checklist.cloudflareMonitors.length === 1
                            ? `Le moniteur ${checklist.cloudflareMonitors[0]} passe`
                            : `Les moniteurs ${checklist.cloudflareMonitors.join(', ')} passent`
                    }}
                    par Cloudflare : une page servie depuis le cache peut masquer une panne de votre serveur.
                    <Link href="/docs/cloudflare#moniteurs-derrière-cloudflare" class="underline">En savoir plus</Link>
                </p>
            </AlertDescription>
        </Alert>
    </section>
</template>
