<script setup lang="ts">
import EmptyState from '@/components/EmptyState.vue';
import FormControl from '@/components/FormControl.vue';
import SettingsSection from '@/components/SettingsSection.vue';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/table';
import AppLayout from '@/layouts/AppLayout.vue';
import { importStatusMeta } from '@/lib/monitoring';
import { formatDateTime } from '@/lib/format';
import type { ImportBatch } from '@/types/monitoring';
import { Link, useForm } from '@inertiajs/vue3';
import { computed } from 'vue';

defineOptions({ layout: AppLayout });

defineProps<{ batches: ImportBatch[] }>();

const form = useForm<{ backup: File | null }>({ backup: null });
const errors = computed(() => form.errors as Record<string, string | undefined>);
const browserTimezone = Intl.DateTimeFormat().resolvedOptions().timeZone;

function select(event: Event) {
    form.backup = (event.target as HTMLInputElement).files?.[0] ?? null;
}

function upload() {
    form.post('/monitor-imports', { forceFormData: true });
}
</script>

<template>
    <header>
        <h1 class="text-xl font-semibold tracking-tight">Import depuis Uptime Kuma</h1>
        <p class="text-sm text-muted-foreground">
            Reprenez vos moniteurs, canaux, maintenances et pages de statut depuis une sauvegarde Uptime Kuma.
        </p>
    </header>

    <div class="space-y-8 pt-2">
        <SettingsSection
            title="Nouvel import"
            description="Fichier de sauvegarde JSON ou base SQLite (.db), 50 Mo maximum. Vous choisirez ce qui est importé à l'étape suivante."
        >
            <form class="space-y-4" @submit.prevent="upload">
                <FormControl id="backup" label="Fichier de sauvegarde" :error="errors.backup">
                    <Input id="backup" type="file" accept=".json,.db,.sqlite" required @change="select" />
                </FormControl>
                <ul class="list-disc space-y-1 pl-5 text-sm text-muted-foreground">
                    <li>Les moniteurs importés restent en pause jusqu'à votre validation.</li>
                    <li>Les secrets (mots de passe, jetons) ne sont jamais affichés.</li>
                </ul>
                <Button type="submit" :disabled="form.processing || form.backup === null">
                    {{ form.processing ? 'Analyse en cours...' : 'Envoyer et analyser' }}
                </Button>
            </form>
        </SettingsSection>

        <SettingsSection title="Historique des imports">
            <EmptyState v-if="!batches.length" title="Aucun import pour le moment" />
            <div v-else class="overflow-x-auto rounded-xl border">
                <Table>
                    <TableHeader>
                        <TableRow>
                            <TableHead class="pl-4">Fichier</TableHead>
                            <TableHead>Source</TableHead>
                            <TableHead>État</TableHead>
                            <TableHead>Date</TableHead>
                            <TableHead class="pr-4"><span class="sr-only">Actions</span></TableHead>
                        </TableRow>
                    </TableHeader>
                    <TableBody>
                        <TableRow v-for="batch in batches" :key="batch.id">
                            <TableCell class="pl-4 font-medium">
                                {{ batch.fileName }}
                                <p v-if="batch.error" class="text-xs font-normal text-destructive">{{ batch.error }}</p>
                            </TableCell>
                            <TableCell class="text-xs text-muted-foreground">
                                {{ batch.format
                                }}<template v-if="batch.sourceVersion"> {{ batch.sourceVersion }}</template>
                                <p v-if="batch.author">{{ batch.author }}</p>
                            </TableCell>
                            <TableCell :class="['text-sm font-medium', importStatusMeta[batch.status]?.class]">
                                {{ importStatusMeta[batch.status]?.label ?? batch.status }}
                            </TableCell>
                            <TableCell class="text-xs text-muted-foreground">
                                {{ formatDateTime(batch.createdAt, browserTimezone) }}
                            </TableCell>
                            <TableCell class="pr-4 text-right">
                                <Button variant="outline" size="sm" as-child>
                                    <Link :href="`/monitor-imports/${batch.id}`">Ouvrir</Link>
                                </Button>
                            </TableCell>
                        </TableRow>
                    </TableBody>
                </Table>
            </div>
        </SettingsSection>
    </div>
</template>
