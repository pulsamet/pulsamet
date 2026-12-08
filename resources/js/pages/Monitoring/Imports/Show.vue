<script setup lang="ts">
import { Alert, AlertDescription } from '@/components/ui/alert';
import { Button } from '@/components/ui/button';
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/table';
import AppLayout from '@/layouts/AppLayout.vue';
import { formatDateTime, formatNumber } from '@/lib/format';
import { importStatusMeta } from '@/lib/monitoring';
import type { ImportBatch, ImportPreview, ImportPreviewItem, ImportResult } from '@/types/monitoring';
import { Link, router, useForm } from '@inertiajs/vue3';
import { Download, TriangleAlert } from '@lucide/vue';
import { computed, ref } from 'vue';

defineOptions({ layout: AppLayout });

const props = defineProps<{
    batch: ImportBatch;
    preview: ImportPreview | null;
    results: ImportResult[];
    canConfirm: boolean;
    canRollback: boolean;
}>();

type Selection = 'monitors' | 'channels' | 'maintenances' | 'status_pages';

const sections: { selection: Selection; title: string; items: ImportPreviewItem[] }[] = props.preview
    ? [
          { selection: 'monitors', title: 'Moniteurs', items: props.preview.monitors },
          { selection: 'channels', title: "Canaux d'alerte", items: props.preview.channels },
          { selection: 'maintenances', title: 'Maintenances', items: props.preview.maintenances },
          { selection: 'status_pages', title: 'Pages de statut', items: props.preview.statusPages },
      ]
    : [];

const selectable = (items: ImportPreviewItem[]) =>
    items.filter((item) => item.compatible && !item.alreadyImported).map((item) => item.sourceId);

const form = useForm({
    monitors: selectable(props.preview?.monitors ?? []),
    channels: selectable(props.preview?.channels ?? []),
    maintenances: selectable(props.preview?.maintenances ?? []),
    status_pages: selectable(props.preview?.statusPages ?? []),
    history: false,
});

const errors = computed(() => form.errors as Record<string, string | undefined>);
const total = computed(
    () => form.monitors.length + form.channels.length + form.maintenances.length + form.status_pages.length,
);
const confirmingRollback = ref(false);
const browserTimezone = Intl.DateTimeFormat().resolvedOptions().timeZone;

const resultLabels: Record<ImportResult['status'], { label: string; class: string }> = {
    created: { label: 'Créé', class: 'text-success' },
    skipped: { label: 'Ignoré', class: 'text-muted-foreground' },
    failed: { label: 'Échec', class: 'text-destructive' },
    deleted: { label: 'Supprimé', class: 'text-muted-foreground' },
    rolled_back: { label: 'Annulé', class: 'text-muted-foreground' },
};

const kindLabels: Record<string, string> = {
    monitor: 'Moniteur',
    channel: 'Canal',
    maintenance: 'Maintenance',
    status_page: 'Page de statut',
};

function confirmImport() {
    form.post(`/monitor-imports/${props.batch.id}/confirmation`, { preserveScroll: true });
}

function rollback() {
    router.post(`/monitor-imports/${props.batch.id}/rollback`, {}, { preserveScroll: true });
}

const checkbox = 'mt-0.5 size-4 shrink-0 accent-primary';
</script>

<template>
    <header class="flex flex-wrap items-start justify-between gap-4">
        <div class="min-w-0">
            <h1 class="truncate text-xl font-semibold tracking-tight">{{ batch.fileName }}</h1>
            <p class="text-sm text-muted-foreground">
                {{ batch.format }}<template v-if="batch.sourceVersion"> {{ batch.sourceVersion }}</template> - envoyé le
                {{ formatDateTime(batch.createdAt, browserTimezone)
                }}<template v-if="batch.author"> par {{ batch.author }}</template>
            </p>
            <p :class="['mt-1 text-sm font-medium', importStatusMeta[batch.status]?.class]">
                {{ importStatusMeta[batch.status]?.label ?? batch.status }}
                <template v-if="batch.importedAt">
                    - importé le {{ formatDateTime(batch.importedAt, browserTimezone) }}</template
                >
                <template v-if="batch.rolledBackAt">
                    - annulé le {{ formatDateTime(batch.rolledBackAt, browserTimezone) }}</template
                >
            </p>
        </div>
        <div class="flex flex-wrap items-center gap-2">
            <Button variant="outline" as-child>
                <a :href="`/monitor-imports/${batch.id}/report`" download><Download /> Rapport</a>
            </Button>
            <Button variant="ghost" as-child><Link href="/monitor-imports">Retour</Link></Button>
        </div>
    </header>

    <Alert v-if="batch.error" variant="destructive">
        <TriangleAlert />
        <AlertDescription>{{ batch.error }}</AlertDescription>
    </Alert>

    <form v-if="preview && canConfirm" class="space-y-6" @submit.prevent="confirmImport">
        <p class="text-sm text-muted-foreground">
            Les moniteurs importés restent en pause jusqu'à votre validation. Les secrets ne sont jamais importés ni
            affichés : ceux à reconfigurer sont indiqués.
        </p>

        <section v-for="section in sections" :key="section.selection" class="space-y-2" :aria-label="section.title">
            <h2 class="text-sm font-semibold">
                {{ section.title }}
                <span class="font-normal text-muted-foreground">
                    ({{ form[section.selection].length }} / {{ section.items.length }})
                </span>
            </h2>
            <p v-if="!section.items.length" class="text-sm text-muted-foreground">Rien à importer.</p>
            <ul v-else class="divide-y rounded-xl border">
                <li v-for="item in section.items" :key="item.sourceId" class="p-3">
                    <label :class="['flex items-start gap-3 text-sm', !item.compatible && 'opacity-70']">
                        <input
                            v-model="form[section.selection]"
                            type="checkbox"
                            :value="item.sourceId"
                            :disabled="!item.compatible"
                            :class="checkbox"
                        />
                        <span class="min-w-0 space-y-1">
                            <span class="block font-medium">
                                {{ item.name }}
                                <span
                                    v-if="item.kumaType ?? item.kind"
                                    class="ml-1 text-xs font-normal text-muted-foreground"
                                >
                                    {{ item.kumaType ?? item.kind }}
                                </span>
                                <span v-if="item.alreadyImported" class="ml-1 text-xs font-normal text-chart-3">
                                    Déjà importé
                                </span>
                            </span>
                            <span v-for="reason in item.reasons" :key="reason" class="block text-xs text-destructive">
                                {{ reason }}
                            </span>
                            <span v-for="warning in item.warnings" :key="warning" class="block text-xs text-chart-3">
                                {{ warning }}
                            </span>
                            <span v-if="item.secretsToReconfigure.length" class="block text-xs text-muted-foreground">
                                Secrets à reconfigurer : {{ item.secretsToReconfigure.join(', ') }}
                            </span>
                        </span>
                    </label>
                </li>
            </ul>
            <p v-if="errors[section.selection]" class="text-sm text-destructive">{{ errors[section.selection] }}</p>
        </section>

        <section v-if="preview.groups.length" class="space-y-1" aria-label="Groupes">
            <h2 class="text-sm font-semibold">Groupes Kuma</h2>
            <p class="text-sm text-muted-foreground">
                {{ preview.groups.map((group) => group.name).join(', ') }}
            </p>
        </section>

        <label class="flex items-start gap-3 text-sm">
            <input v-model="form.history" type="checkbox" :class="checkbox" />
            <span>
                Importer l'historique des vérifications ({{ formatNumber(preview.heartbeats.count) }} mesures)
                <span v-if="preview.heartbeats.truncated" class="block text-xs text-muted-foreground">
                    L'historique est trop volumineux : seules les mesures les plus récentes seront reprises.
                </span>
            </span>
        </label>

        <div class="flex flex-wrap items-center gap-3">
            <Button type="submit" :disabled="form.processing || total === 0">
                Importer la sélection ({{ total }})
            </Button>
            <Button variant="ghost" as-child><Link href="/monitor-imports">Annuler</Link></Button>
        </div>
    </form>

    <section v-if="results.length" class="space-y-2" aria-label="Résultats">
        <h2 class="text-sm font-semibold">Résultats</h2>
        <div class="overflow-x-auto rounded-xl border">
            <Table>
                <TableHeader>
                    <TableRow>
                        <TableHead class="pl-4">Élément</TableHead>
                        <TableHead>Type</TableHead>
                        <TableHead>Résultat</TableHead>
                        <TableHead class="pr-4">Détail</TableHead>
                    </TableRow>
                </TableHeader>
                <TableBody>
                    <TableRow v-for="(result, index) in results" :key="index">
                        <TableCell class="pl-4 font-medium">{{ result.name }}</TableCell>
                        <TableCell>{{ kindLabels[result.kind] ?? result.kind }}</TableCell>
                        <TableCell :class="['font-medium', resultLabels[result.status].class]">
                            {{ resultLabels[result.status].label }}
                        </TableCell>
                        <TableCell class="pr-4 text-xs text-muted-foreground">{{ result.message ?? '-' }}</TableCell>
                    </TableRow>
                </TableBody>
            </Table>
        </div>
    </section>

    <section v-if="canRollback" class="space-y-3 border-t pt-6" aria-label="Annuler l'import">
        <h2 class="text-sm font-semibold text-destructive">Annuler l'import</h2>
        <p class="text-sm text-muted-foreground">
            Les éléments créés par cet import seront supprimés, avec leur historique. Les modifications faites depuis
            sur ces éléments seront perdues.
        </p>
        <Button v-if="!confirmingRollback" type="button" variant="destructive" @click="confirmingRollback = true">
            Annuler l'import
        </Button>
        <div v-else class="flex flex-wrap items-center gap-3">
            <span class="text-sm text-muted-foreground">Suppression définitive.</span>
            <Button type="button" variant="destructive" @click="rollback">Confirmer l'annulation</Button>
            <Button type="button" variant="ghost" @click="confirmingRollback = false">Garder l'import</Button>
        </div>
    </section>
</template>
