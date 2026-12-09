<script setup lang="ts">
import EmptyState from '@/components/EmptyState.vue';
import FormControl from '@/components/FormControl.vue';
import TimezoneField from '@/components/TimezoneField.vue';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { NativeSelect, NativeSelectOption } from '@/components/ui/native-select';
import { Sheet, SheetContent, SheetDescription, SheetFooter, SheetHeader, SheetTitle } from '@/components/ui/sheet';
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/table';
import { Textarea } from '@/components/ui/textarea';
import AppLayout from '@/layouts/AppLayout.vue';
import { formatInstant } from '@/lib/monitoring';
import type { MaintenanceKind, MaintenanceMonitorOption, MaintenanceWindow } from '@/types/monitoring';
import { router, useForm } from '@inertiajs/vue3';
import { Plus } from '@lucide/vue';
import { computed, onMounted, ref } from 'vue';

defineOptions({ layout: AppLayout });

const props = defineProps<{
    windows: MaintenanceWindow[];
    monitors: MaintenanceMonitorOption[];
    prefillSiteId: number | null;
}>();

const weekdayLabels = ['Lundi', 'Mardi', 'Mercredi', 'Jeudi', 'Vendredi', 'Samedi', 'Dimanche'];
const timezones = ['UTC', ...Intl.supportedValuesOf('timeZone').filter((name) => name !== 'UTC')];
const browserTimezone = Intl.DateTimeFormat().resolvedOptions().timeZone;

const blank = {
    title: '',
    reason: '',
    kind: 'once' as MaintenanceKind,
    timezone: timezones.includes(browserTimezone) ? browserTimezone : 'UTC',
    starts_at: '',
    ends_at: '',
    weekdays: [] as number[],
    start_time: '',
    end_time: '',
    monitor_ids: [] as string[],
    active: true,
};

const form = useForm({ ...blank });
const editing = ref<MaintenanceWindow | null>(null);
const open = ref(false);
const confirmingDeletion = ref<number | null>(null);

const errors = computed(() => form.errors as Record<string, string | undefined>);
const endsNextDay = computed(
    () => form.kind === 'weekly' && form.start_time !== '' && form.end_time !== '' && form.end_time < form.start_time,
);

form.transform((data) =>
    data.kind === 'once'
        ? { ...data, weekdays: [], start_time: null, end_time: null }
        : { ...data, starts_at: null, ends_at: null },
);

function openCreate() {
    editing.value = null;
    form.defaults({ ...blank });
    form.reset();
    form.clearErrors();
    open.value = true;
}

onMounted(() => {
    if (props.prefillSiteId === null) {
        return;
    }

    openCreate();
    form.monitor_ids = props.monitors
        .filter((monitor) => monitor.siteId === props.prefillSiteId)
        .map((monitor) => monitor.id);
});

function openEdit(window: MaintenanceWindow) {
    editing.value = window;
    form.defaults({
        title: window.title,
        reason: window.reason,
        kind: window.kind,
        timezone: window.timezone,
        starts_at: window.starts_at ?? '',
        ends_at: window.ends_at ?? '',
        weekdays: [...window.weekdays],
        start_time: window.start_time ?? '',
        end_time: window.end_time ?? '',
        monitor_ids: [...window.monitor_ids],
        active: window.active,
    });
    form.reset();
    form.clearErrors();
    open.value = true;
}

function submit() {
    const options = { preserveScroll: true, onSuccess: () => (open.value = false) };

    if (editing.value) {
        form.put(`/maintenance-windows/${editing.value.id}`, options);
    } else {
        form.post('/maintenance-windows', options);
    }
}

function destroy(window: MaintenanceWindow) {
    router.delete(`/maintenance-windows/${window.id}`, {
        preserveScroll: true,
        onSuccess: () => (confirmingDeletion.value = null),
    });
}

function planning(window: MaintenanceWindow): string {
    if (window.kind === 'weekly') {
        const days = window.weekdays.map((day) => weekdayLabels[day - 1]?.slice(0, 3)).join(', ');
        const nextDay = window.start_time && window.end_time && window.end_time < window.start_time ? ' (+1 j)' : '';

        return `${days}, ${window.start_time ?? ''} - ${window.end_time ?? ''}${nextDay}`;
    }

    return `${window.starts_at?.replace('T', ' ') ?? ''} - ${window.ends_at?.replace('T', ' ') ?? ''}`;
}

const monitorName = (id: string) => props.monitors.find((monitor) => monitor.id === id)?.name ?? id;

const checkbox = 'size-4 accent-primary';
</script>

<template>
    <header class="flex items-center justify-between gap-4">
        <div>
            <h1 class="text-xl font-semibold tracking-tight">Maintenances planifiées</h1>
            <p class="text-sm text-muted-foreground">
                Pendant une maintenance, les contrôles continuent mais les alertes sont suspendues. Une panne qui
                persiste après la fin est notifiée une seule fois.
            </p>
        </div>
        <Button type="button" @click="openCreate"><Plus /> Planifier</Button>
    </header>

    <EmptyState
        v-if="!windows.length"
        title="Aucune maintenance planifiée"
        description="Planifiez une fenêtre pour éviter les alertes pendant vos interventions."
    >
        <Button type="button" @click="openCreate"><Plus /> Planifier</Button>
    </EmptyState>

    <div v-else class="overflow-x-auto rounded-xl border">
        <Table>
            <TableHeader>
                <TableRow>
                    <TableHead class="pl-4">Titre</TableHead>
                    <TableHead>Planning</TableHead>
                    <TableHead>Moniteurs</TableHead>
                    <TableHead>État</TableHead>
                    <TableHead class="pr-4"><span class="sr-only">Actions</span></TableHead>
                </TableRow>
            </TableHeader>
            <TableBody>
                <TableRow v-for="window in windows" :key="window.id">
                    <TableCell class="pl-4 font-medium">
                        {{ window.title }}
                        <p v-if="window.reason" class="text-xs font-normal text-muted-foreground">
                            {{ window.reason }}
                        </p>
                    </TableCell>
                    <TableCell class="text-sm">
                        {{ window.kind === 'weekly' ? 'Hebdomadaire' : 'Ponctuelle' }}
                        <p class="text-xs text-muted-foreground">{{ planning(window) }} ({{ window.timezone }})</p>
                    </TableCell>
                    <TableCell class="max-w-56 text-xs text-muted-foreground">
                        {{ window.monitor_ids.map(monitorName).join(', ') || '-' }}
                    </TableCell>
                    <TableCell>
                        <Badge v-if="window.inProgress">En cours</Badge>
                        <Badge v-else-if="!window.active" variant="outline">Inactive</Badge>
                        <span v-else-if="window.nextStart" class="text-xs text-muted-foreground">
                            Prochaine : {{ formatInstant(window.nextStart, window.timezone) }}
                        </span>
                        <span v-else class="text-xs text-muted-foreground">Terminée</span>
                    </TableCell>
                    <TableCell class="pr-4">
                        <div
                            v-if="confirmingDeletion !== window.id"
                            class="flex flex-wrap items-center justify-end gap-2"
                        >
                            <Button type="button" variant="outline" size="sm" @click="openEdit(window)">
                                Modifier
                            </Button>
                            <Button
                                type="button"
                                variant="ghost"
                                size="sm"
                                class="text-destructive hover:text-destructive"
                                @click="confirmingDeletion = window.id"
                            >
                                Supprimer
                            </Button>
                        </div>
                        <div v-else class="flex flex-wrap items-center justify-end gap-2">
                            <span class="text-sm text-muted-foreground">Suppression définitive.</span>
                            <Button type="button" variant="destructive" size="sm" @click="destroy(window)">
                                Confirmer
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

    <Sheet v-model:open="open">
        <SheetContent class="overflow-y-auto sm:max-w-md">
            <form class="flex flex-col gap-4" @submit.prevent="submit">
                <SheetHeader>
                    <SheetTitle>{{ editing ? 'Modifier la maintenance' : 'Planifier une maintenance' }}</SheetTitle>
                    <SheetDescription>
                        Les contrôles continuent pendant la fenêtre, seules les alertes sont suspendues.
                    </SheetDescription>
                </SheetHeader>

                <div class="space-y-4 px-4">
                    <FormControl id="maintenance-title" label="Titre" :error="errors.title">
                        <Input id="maintenance-title" v-model="form.title" required />
                    </FormControl>

                    <FormControl id="maintenance-reason" label="Raison" :error="errors.reason">
                        <Textarea id="maintenance-reason" v-model="form.reason" rows="2" />
                    </FormControl>

                    <FormControl id="maintenance-kind" label="Récurrence" :error="errors.kind">
                        <NativeSelect id="maintenance-kind" v-model="form.kind" class="w-full">
                            <NativeSelectOption value="once">Ponctuelle</NativeSelectOption>
                            <NativeSelectOption value="weekly">Hebdomadaire</NativeSelectOption>
                        </NativeSelect>
                    </FormControl>

                    <TimezoneField
                        :key="`${editing?.id ?? 'new'}-${open}`"
                        label="Fuseau horaire"
                        name="maintenance-timezone"
                        :options="timezones"
                        :default-value="form.timezone"
                        :error="errors.timezone"
                        @select="form.timezone = $event"
                    />

                    <template v-if="form.kind === 'once'">
                        <FormControl
                            id="maintenance-starts-at"
                            label="Début"
                            :error="errors.starts_at"
                            hint="Heure locale du fuseau choisi."
                        >
                            <Input id="maintenance-starts-at" v-model="form.starts_at" type="datetime-local" required />
                        </FormControl>
                        <FormControl id="maintenance-ends-at" label="Fin" :error="errors.ends_at">
                            <Input id="maintenance-ends-at" v-model="form.ends_at" type="datetime-local" required />
                        </FormControl>
                    </template>

                    <template v-else>
                        <fieldset class="space-y-2">
                            <legend class="text-sm font-medium">Jours</legend>
                            <div class="flex flex-wrap gap-x-4 gap-y-2">
                                <label
                                    v-for="(label, index) in weekdayLabels"
                                    :key="label"
                                    class="flex items-center gap-2 text-sm"
                                >
                                    <input
                                        v-model="form.weekdays"
                                        type="checkbox"
                                        :value="index + 1"
                                        :class="checkbox"
                                    />
                                    {{ label }}
                                </label>
                            </div>
                            <p v-if="errors.weekdays" class="text-sm text-destructive">{{ errors.weekdays }}</p>
                        </fieldset>
                        <div class="grid grid-cols-2 gap-4">
                            <FormControl id="maintenance-start-time" label="Début" :error="errors.start_time">
                                <Input id="maintenance-start-time" v-model="form.start_time" type="time" required />
                            </FormControl>
                            <FormControl id="maintenance-end-time" label="Fin" :error="errors.end_time">
                                <Input id="maintenance-end-time" v-model="form.end_time" type="time" required />
                            </FormControl>
                        </div>
                        <p class="text-xs text-muted-foreground">
                            Une fin antérieure au début s'étend jusqu'au lendemain.
                            <span v-if="endsNextDay" class="font-medium text-foreground">
                                Cette fenêtre se termine le jour suivant.
                            </span>
                        </p>
                    </template>

                    <fieldset class="space-y-2">
                        <legend class="text-sm font-medium">Moniteurs concernés</legend>
                        <p v-if="!monitors.length" class="text-sm text-muted-foreground">Aucun moniteur disponible.</p>
                        <label v-for="monitor in monitors" :key="monitor.id" class="flex items-start gap-2 text-sm">
                            <input
                                v-model="form.monitor_ids"
                                type="checkbox"
                                :value="monitor.id"
                                :class="[checkbox, 'mt-0.5']"
                            />
                            <span>
                                {{ monitor.name }}
                                <span class="block truncate font-mono text-xs text-muted-foreground">
                                    {{ monitor.target }}
                                </span>
                            </span>
                        </label>
                        <p v-if="errors.monitor_ids" class="text-sm text-destructive">{{ errors.monitor_ids }}</p>
                    </fieldset>

                    <label class="flex items-center gap-2 text-sm">
                        <input v-model="form.active" type="checkbox" :class="checkbox" />
                        Maintenance active
                    </label>
                </div>

                <SheetFooter>
                    <Button type="submit" :disabled="form.processing">Enregistrer</Button>
                    <Button type="button" variant="ghost" @click="open = false">Annuler</Button>
                </SheetFooter>
            </form>
        </SheetContent>
    </Sheet>
</template>
