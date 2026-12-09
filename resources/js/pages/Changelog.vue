<script setup lang="ts">
import ReleaseNotes from '@/components/ReleaseNotes.vue';
import { Badge } from '@/components/ui/badge';
import AppLayout from '@/layouts/AppLayout.vue';
import { formatDate } from '@/lib/format';
import { Link } from '@inertiajs/vue3';

defineOptions({ layout: AppLayout });

type Section = { title: string; items: string[] };

type Release = {
    version: string;
    date: string | null;
    sections: Section[];
};

defineProps<{
    current: string;
    update: (Release & { url: string }) | null;
    releases: Release[];
}>();
</script>

<template>
    <header class="space-y-1">
        <h1 class="text-xl font-semibold tracking-tight">Nouveautés</h1>
        <p class="text-sm text-muted-foreground">
            Ce qui a changé à chaque version de Pulsamet. Cette instance tourne en version {{ current }}.
        </p>
    </header>

    <section v-if="update" class="rounded-xl border border-primary/40 bg-primary/5 px-5 py-4" aria-labelledby="update">
        <div class="flex flex-wrap items-baseline gap-x-3 gap-y-1">
            <h2 id="update" class="text-base font-semibold tabular-nums">Version {{ update.version }} disponible</h2>
            <time v-if="update.date" :datetime="update.date" class="text-sm text-muted-foreground">
                {{ formatDate(update.date) }}
            </time>
            <a
                :href="update.url"
                target="_blank"
                rel="noopener"
                class="text-sm text-muted-foreground underline underline-offset-4 hover:text-foreground"
            >
                Voir sur GitHub
            </a>
        </div>

        <ReleaseNotes v-if="update.sections.length" :sections="update.sections" class="mt-3" />

        <div class="mt-4 space-y-2 border-t border-primary/20 pt-4 text-sm">
            <h3 class="font-medium">Installer cette version</h3>
            <ol class="list-decimal space-y-1 pl-5 marker:text-muted-foreground">
                <li>
                    Faites une sauvegarde depuis la page
                    <Link href="/backups" class="underline underline-offset-4">Sauvegardes</Link>.
                </li>
                <li>
                    Dans le fichier <code class="rounded bg-muted px-1 py-0.5 font-mono text-xs">.env</code> du serveur,
                    mettez
                    <code class="rounded bg-muted px-1 py-0.5 font-mono text-xs"
                        >PULSAMET_VERSION={{ update.version }}</code
                    >.
                </li>
                <li>
                    Dans le dossier de l'installation, lancez
                    <code class="rounded bg-muted px-1 py-0.5 font-mono text-xs">docker compose pull</code> puis
                    <code class="rounded bg-muted px-1 py-0.5 font-mono text-xs">docker compose up -d</code>.
                </li>
            </ol>
            <p class="text-muted-foreground">
                Le détail est dans la
                <Link href="/docs/operations#mises-a-jour" class="underline underline-offset-4">documentation</Link>.
            </p>
        </div>
    </section>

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

        <ReleaseNotes :sections="release.sections" class="mt-3" />
    </section>
</template>
