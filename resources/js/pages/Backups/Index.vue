<script setup lang="ts">
import { Form, router, useForm, usePoll } from '@inertiajs/vue3';
import { CircleAlert, LoaderCircle } from '@lucide/vue';
import { computed, ref, watch } from 'vue';
import SettingsSection from '@/components/SettingsSection.vue';
import TimezoneField from '@/components/TimezoneField.vue';
import { Alert, AlertDescription } from '@/components/ui/alert';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Field, FieldDescription, FieldError, FieldLabel } from '@/components/ui/field';
import { Input } from '@/components/ui/input';
import { NativeSelect, NativeSelectOption } from '@/components/ui/native-select';
import { Sheet, SheetContent, SheetDescription, SheetFooter, SheetHeader, SheetTitle } from '@/components/ui/sheet';
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/table';
import AppLayout from '@/layouts/AppLayout.vue';
import { formatBytes, formatDateTime } from '@/lib/format';
import type {
    BackupFailure,
    BackupFrequency,
    BackupRestoreResult,
    BackupRunning,
    BackupSchedule,
    BackupSummary,
} from '@/types/backups';

defineOptions({ layout: AppLayout });

const props = defineProps<{
    schedule: BackupSchedule;
    nextRunAt: number | null;
    running: BackupRunning | null;
    lastFailure: BackupFailure | null;
    lastRestore: BackupRestoreResult | null;
    backups: BackupSummary[];
}>();

const browserTimezone = Intl.DateTimeFormat().resolvedOptions().timeZone;

const frequency = ref<BackupFrequency>(props.schedule.frequency);
const timezone = ref(props.schedule.timezone);

const timezones = computed(() => {
    const names = Intl.supportedValuesOf('timeZone').filter((name) => name !== 'UTC');

    return ['UTC', ...names];
});

const weekdays = ['Lundi', 'Mardi', 'Mercredi', 'Jeudi', 'Vendredi', 'Samedi', 'Dimanche'];

const poll = usePoll(5_000, {}, { autoStart: false });

watch(
    () => props.running !== null,
    (running) => (running ? poll.start() : poll.stop()),
    { immediate: true },
);

const nextRun = computed(() =>
    props.nextRunAt === null ? null : formatDateTime(props.nextRunAt, props.schedule.timezone),
);

const confirmingDeletion = ref<string | null>(null);
const restoring = ref<BackupSummary | null>(null);

const restoreForm = useForm({ confirmation: '' });

const restoreDialogOpen = computed({
    get: () => restoring.value !== null,
    set: (open: boolean) => {
        if (!open) {
            restoring.value = null;
        }
    },
});

function openRestore(backup: BackupSummary) {
    restoreForm.reset();
    restoreForm.clearErrors();
    restoring.value = backup;
}

function restore() {
    if (restoring.value === null) {
        return;
    }

    restoreForm.post(`/backups/${restoring.value.id}/restoration`, {
        onSuccess: () => (restoring.value = null),
    });
}

function startBackup() {
    router.post('/backups', {}, { preserveScroll: true });
}

function destroy(backup: BackupSummary) {
    router.delete(`/backups/${backup.id}`, {
        preserveScroll: true,
        onSuccess: () => (confirmingDeletion.value = null),
    });
}

const display = (timestamp: number) => formatDateTime(timestamp, browserTimezone);

function displayBackupId(id: string): string {
    const [, year, month, day, hour, minute, second] = /^(\d{4})(\d{2})(\d{2})-(\d{2})(\d{2})(\d{2})$/.exec(id) ?? [];

    return year === undefined ? id : display(Date.UTC(+year, +month - 1, +day, +hour, +minute, +second));
}
</script>

<template>
    <header class="space-y-1">
        <h1 class="text-xl font-semibold tracking-tight">Sauvegardes</h1>
        <p class="text-sm text-muted-foreground">
            Les sauvegardes contiennent les comptes, les sites et toutes les statistiques (PostgreSQL et ClickHouse).
            Elles sont stockées sur le serveur : pensez à les copier régulièrement hors du serveur.
        </p>
    </header>

    <div class="space-y-3" aria-live="polite">
        <Alert v-if="running" class="border-chart-3/40" role="status">
            <LoaderCircle class="animate-spin" />
            <AlertDescription class="text-foreground">
                {{ running.kind === 'backup' ? 'Sauvegarde en cours…' : 'Restauration en cours…' }}
                <span class="text-muted-foreground">Démarrée le {{ display(running.startedAt) }}.</span>
            </AlertDescription>
        </Alert>

        <Alert v-if="lastFailure" variant="destructive">
            <CircleAlert />
            <AlertDescription>
                La dernière sauvegarde a échoué le {{ display(lastFailure.at) }} : {{ lastFailure.message }}
            </AlertDescription>
        </Alert>

        <template v-if="lastRestore">
            <Alert v-if="lastRestore.failure" variant="destructive">
                <CircleAlert />
                <AlertDescription>
                    Dernière restauration : sauvegarde du {{ displayBackupId(lastRestore.backupId) }}, le
                    {{ display(lastRestore.at) }}. Échec : {{ lastRestore.failure }}
                </AlertDescription>
            </Alert>
            <p v-else class="text-sm text-muted-foreground">
                Dernière restauration : sauvegarde du {{ displayBackupId(lastRestore.backupId) }}, le
                {{ display(lastRestore.at) }}.
            </p>
        </template>
    </div>

    <div class="space-y-8 pt-2">
        <SettingsSection
            title="Planification"
            description="Sauvegarde automatique de la base. Les sauvegardes lancées à la main ne sont jamais supprimées automatiquement."
        >
            <Form action="/backups/schedule" method="put" class="space-y-5" #default="{ errors, processing }">
                <Field :data-invalid="errors.frequency ? true : undefined">
                    <FieldLabel for="frequency">Fréquence</FieldLabel>
                    <NativeSelect
                        id="frequency"
                        v-model="frequency"
                        name="frequency"
                        class="w-full"
                        :aria-invalid="errors.frequency ? true : undefined"
                    >
                        <NativeSelectOption value="off">Désactivée</NativeSelectOption>
                        <NativeSelectOption value="daily">Tous les jours</NativeSelectOption>
                        <NativeSelectOption value="weekly">Chaque semaine</NativeSelectOption>
                    </NativeSelect>
                    <FieldError v-if="errors.frequency">{{ errors.frequency }}</FieldError>
                </Field>

                <Field v-show="frequency === 'weekly'" :data-invalid="errors.weekday ? true : undefined">
                    <FieldLabel for="weekday">Jour de la semaine</FieldLabel>
                    <NativeSelect
                        id="weekday"
                        name="weekday"
                        class="w-full"
                        :model-value="String(schedule.weekday)"
                        :aria-invalid="errors.weekday ? true : undefined"
                    >
                        <NativeSelectOption v-for="(label, index) in weekdays" :key="label" :value="String(index + 1)">
                            {{ label }}
                        </NativeSelectOption>
                    </NativeSelect>
                    <FieldError v-if="errors.weekday">{{ errors.weekday }}</FieldError>
                </Field>

                <Field :data-invalid="errors.time ? true : undefined">
                    <FieldLabel for="time">Heure</FieldLabel>
                    <Input
                        id="time"
                        name="time"
                        type="time"
                        required
                        :default-value="schedule.time"
                        :aria-invalid="errors.time ? true : undefined"
                    />
                    <FieldError v-if="errors.time">{{ errors.time }}</FieldError>
                </Field>

                <TimezoneField
                    label="Fuseau horaire"
                    name="timezone"
                    :options="timezones"
                    :default-value="timezone"
                    :error="errors.timezone"
                />

                <Field :data-invalid="errors.keep ? true : undefined">
                    <FieldLabel for="keep">Sauvegardes automatiques à garder</FieldLabel>
                    <Input
                        id="keep"
                        name="keep"
                        type="number"
                        min="1"
                        max="365"
                        required
                        :default-value="schedule.keep"
                        :aria-invalid="errors.keep ? true : undefined"
                    />
                    <FieldDescription>Entre 1 et 365. Les plus anciennes sont supprimées ensuite.</FieldDescription>
                    <FieldError v-if="errors.keep">{{ errors.keep }}</FieldError>
                </Field>

                <div class="flex flex-wrap items-center gap-4">
                    <Button type="submit" :disabled="processing">Enregistrer</Button>
                    <p class="text-sm text-muted-foreground">
                        <template v-if="nextRun"
                            >Prochaine sauvegarde : {{ nextRun }} ({{ schedule.timezone }})</template
                        >
                        <template v-else>Aucune sauvegarde automatique</template>
                    </p>
                </div>
            </Form>
        </SettingsSection>

        <SettingsSection title="Sauvegardes" description="Restaurez ou supprimez une sauvegarde existante.">
            <div class="space-y-4">
                <Button type="button" :disabled="running !== null" @click="startBackup">Sauvegarder maintenant</Button>

                <p v-if="!backups.length" class="text-sm text-muted-foreground">Aucune sauvegarde pour le moment.</p>

                <Table v-else>
                    <TableHeader>
                        <TableRow>
                            <TableHead>Date</TableHead>
                            <TableHead>Type</TableHead>
                            <TableHead class="text-right">Taille</TableHead>
                            <TableHead>Version</TableHead>
                            <TableHead>Actions</TableHead>
                        </TableRow>
                    </TableHeader>
                    <TableBody>
                        <TableRow v-for="backup in backups" :key="backup.id">
                            <TableCell class="whitespace-nowrap">{{ display(backup.createdAt) }}</TableCell>
                            <TableCell>
                                <Badge :variant="backup.trigger === 'manual' ? 'default' : 'secondary'">
                                    {{ backup.trigger === 'manual' ? 'Manuelle' : 'Automatique' }}
                                </Badge>
                            </TableCell>
                            <TableCell class="text-right tabular-nums">{{ formatBytes(backup.sizeBytes) }}</TableCell>
                            <TableCell class="tabular-nums">{{ backup.version }}</TableCell>
                            <TableCell>
                                <div v-if="confirmingDeletion !== backup.id" class="flex flex-wrap items-center gap-2">
                                    <Button
                                        type="button"
                                        variant="outline"
                                        size="sm"
                                        :disabled="!backup.restorable || running !== null"
                                        :title="backup.reason ?? undefined"
                                        @click="openRestore(backup)"
                                    >
                                        Restaurer
                                    </Button>
                                    <Button
                                        type="button"
                                        variant="ghost"
                                        size="sm"
                                        class="text-destructive hover:text-destructive"
                                        @click="confirmingDeletion = backup.id"
                                    >
                                        Supprimer
                                    </Button>
                                    <p
                                        v-if="!backup.restorable && backup.reason"
                                        class="basis-full text-xs text-muted-foreground"
                                    >
                                        {{ backup.reason }}
                                    </p>
                                </div>
                                <div v-else class="flex flex-wrap items-center gap-2">
                                    <span class="text-sm text-muted-foreground">Suppression définitive.</span>
                                    <Button type="button" variant="destructive" size="sm" @click="destroy(backup)">
                                        Confirmer la suppression
                                    </Button>
                                    <Button type="button" variant="ghost" size="sm" @click="confirmingDeletion = null">
                                        Annuler
                                    </Button>
                                </div>
                            </TableCell>
                        </TableRow>
                    </TableBody>
                </Table>
            </div>
        </SettingsSection>
    </div>

    <Sheet v-model:open="restoreDialogOpen">
        <SheetContent side="bottom" class="mx-auto max-w-lg rounded-t-xl sm:max-w-lg">
            <form v-if="restoring" class="flex flex-col gap-4" @submit.prevent="restore">
                <SheetHeader>
                    <SheetTitle>Restaurer la sauvegarde du {{ display(restoring.createdAt) }}</SheetTitle>
                    <SheetDescription>
                        Les comptes, les sites et les statistiques actuels seront remplacés par ceux de la sauvegarde du
                        {{ display(restoring.createdAt) }}. Ce qui a été collecté depuis sera perdu. La planification
                        des sauvegardes est conservée.
                    </SheetDescription>
                </SheetHeader>

                <div class="px-4">
                    <Field :data-invalid="restoreForm.errors.confirmation ? true : undefined">
                        <FieldLabel for="confirmation">
                            Tapez <span class="font-mono">{{ restoring.id }}</span> pour confirmer
                        </FieldLabel>
                        <Input
                            id="confirmation"
                            v-model="restoreForm.confirmation"
                            autocomplete="off"
                            autocapitalize="off"
                            spellcheck="false"
                            class="font-mono"
                            :aria-invalid="restoreForm.errors.confirmation ? true : undefined"
                        />
                        <FieldError v-if="restoreForm.errors.confirmation">
                            {{ restoreForm.errors.confirmation }}
                        </FieldError>
                    </Field>
                </div>

                <SheetFooter>
                    <Button
                        type="submit"
                        variant="destructive"
                        :disabled="restoreForm.confirmation !== restoring.id || restoreForm.processing"
                    >
                        Restaurer
                    </Button>
                    <Button type="button" variant="ghost" @click="restoring = null">Annuler</Button>
                </SheetFooter>
            </form>
        </SheetContent>
    </Sheet>
</template>
