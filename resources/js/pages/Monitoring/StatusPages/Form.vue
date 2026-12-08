<script setup lang="ts">
import FormControl from '@/components/FormControl.vue';
import SettingsSection from '@/components/SettingsSection.vue';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { NativeSelect, NativeSelectOption } from '@/components/ui/native-select';
import { Textarea } from '@/components/ui/textarea';
import AppLayout from '@/layouts/AppLayout.vue';
import { announcementKinds, announcementTones, formatInstant } from '@/lib/monitoring';
import type { AnnouncementKind, StatusAnnouncementRow, StatusPageFormValues } from '@/types/monitoring';
import { Link, router, useForm } from '@inertiajs/vue3';
import { ArrowDown, ArrowUp, ExternalLink, Plus, Trash2 } from '@lucide/vue';
import { computed, ref } from 'vue';

defineOptions({ layout: AppLayout });

const props = defineProps<{
    page: StatusPageFormValues;
    monitors: { id: string; name: string }[];
    announcements: StatusAnnouncementRow[];
}>();

const isEdit = computed(() => props.page.id !== undefined);

const form = useForm({
    slug: props.page.slug,
    title: props.page.title,
    description: props.page.description,
    logo_url: props.page.logo_url,
    published: props.page.published,
    monitors: props.page.monitors.map((monitor) => ({ ...monitor })),
});

const announcement = useForm({ title: '', body: '', kind: 'info' as AnnouncementKind });

const errors = computed(() => form.errors as Record<string, string | undefined>);
const announcementErrors = computed(() => announcement.errors as Record<string, string | undefined>);

const monitorName = (id: string) => props.monitors.find((monitor) => monitor.id === id)?.name ?? id;
const available = computed(() =>
    props.monitors.filter((monitor) => !form.monitors.some((selected) => selected.monitor_id === monitor.id)),
);

const toAdd = ref('');
const confirmingDeletion = ref(false);

function addMonitor() {
    if (toAdd.value === '') {
        return;
    }

    form.monitors.push({ monitor_id: toAdd.value, group_name: '', display_name: '' });
    toAdd.value = '';
}

function move(index: number, offset: number) {
    const target = index + offset;

    if (target < 0 || target >= form.monitors.length) {
        return;
    }

    const [item] = form.monitors.splice(index, 1);
    form.monitors.splice(target, 0, item!);
}

function submit() {
    if (isEdit.value) {
        form.put(`/status-pages/${props.page.slug}`, { preserveScroll: true });
    } else {
        form.post('/status-pages');
    }
}

function destroy() {
    router.delete(`/status-pages/${props.page.slug}`);
}

function publish() {
    announcement.post(`/status-pages/${props.page.slug}/announcements`, {
        preserveScroll: true,
        onSuccess: () => announcement.reset(),
    });
}

function endAnnouncement(row: StatusAnnouncementRow) {
    router.put(`/status-pages/${props.page.slug}/announcements/${row.id}`, {}, { preserveScroll: true });
}

function removeAnnouncement(row: StatusAnnouncementRow) {
    router.delete(`/status-pages/${props.page.slug}/announcements/${row.id}`, { preserveScroll: true });
}

const checkbox = 'size-4 accent-primary';
</script>

<template>
    <header class="flex items-center justify-between gap-4">
        <div>
            <h1 class="text-xl font-semibold tracking-tight">
                {{ isEdit ? 'Modifier la page de statut' : 'Créer une page de statut' }}
            </h1>
            <p class="text-sm text-muted-foreground">
                Choisissez les services affichés publiquement et la façon de les présenter.
            </p>
        </div>
        <Button v-if="isEdit && page.published && page.url" variant="outline" as-child>
            <a :href="page.url" target="_blank" rel="noopener noreferrer">Voir la page <ExternalLink /></a>
        </Button>
    </header>

    <form class="space-y-6 pt-2" @submit.prevent="submit">
        <div class="grid gap-5 sm:grid-cols-2">
            <FormControl id="status-title" label="Titre" :error="errors.title">
                <Input id="status-title" v-model="form.title" required />
            </FormControl>
            <FormControl
                id="status-slug"
                label="Adresse"
                :error="errors.slug"
                hint="Lettres minuscules, chiffres et tirets."
            >
                <Input id="status-slug" v-model="form.slug" autocomplete="off" required />
            </FormControl>
            <FormControl id="status-description" label="Description" :error="errors.description" class="sm:col-span-2">
                <Textarea id="status-description" v-model="form.description" rows="2" />
            </FormControl>
            <FormControl id="status-logo" label="Adresse du logo" :error="errors.logo_url" class="sm:col-span-2">
                <Input id="status-logo" v-model="form.logo_url" type="url" />
            </FormControl>
        </div>

        <label class="flex items-center gap-2 text-sm">
            <input v-model="form.published" type="checkbox" :class="checkbox" />
            Page publiée (accessible sans connexion)
        </label>

        <section class="space-y-3" aria-label="Services affichés">
            <h2 class="text-sm font-semibold">Services affichés</h2>
            <p v-if="errors.monitors" class="text-sm text-destructive">{{ errors.monitors }}</p>

            <ul v-if="form.monitors.length" class="divide-y rounded-xl border">
                <li
                    v-for="(item, index) in form.monitors"
                    :key="item.monitor_id"
                    class="grid items-end gap-3 p-3 sm:grid-cols-[minmax(0,1fr)_minmax(0,1fr)_minmax(0,1fr)_auto]"
                >
                    <p class="truncate text-sm font-medium sm:pb-2">{{ monitorName(item.monitor_id) }}</p>
                    <FormControl :id="`group-${index}`" label="Groupe">
                        <Input :id="`group-${index}`" v-model="item.group_name" placeholder="Sans groupe" />
                    </FormControl>
                    <FormControl :id="`display-${index}`" label="Nom affiché">
                        <Input
                            :id="`display-${index}`"
                            v-model="item.display_name"
                            :placeholder="monitorName(item.monitor_id)"
                        />
                    </FormControl>
                    <div class="flex gap-1">
                        <Button
                            type="button"
                            variant="ghost"
                            size="icon-sm"
                            aria-label="Monter"
                            :disabled="index === 0"
                            @click="move(index, -1)"
                        >
                            <ArrowUp />
                        </Button>
                        <Button
                            type="button"
                            variant="ghost"
                            size="icon-sm"
                            aria-label="Descendre"
                            :disabled="index === form.monitors.length - 1"
                            @click="move(index, 1)"
                        >
                            <ArrowDown />
                        </Button>
                        <Button
                            type="button"
                            variant="ghost"
                            size="icon-sm"
                            aria-label="Retirer"
                            class="text-destructive hover:text-destructive"
                            @click="form.monitors.splice(index, 1)"
                        >
                            <Trash2 />
                        </Button>
                    </div>
                </li>
            </ul>
            <p v-else class="text-sm text-muted-foreground">Aucun service sélectionné.</p>

            <div v-if="available.length" class="flex flex-wrap items-center gap-2">
                <label class="sr-only" for="status-add-monitor">Ajouter un moniteur</label>
                <NativeSelect id="status-add-monitor" v-model="toAdd" class="w-auto min-w-56">
                    <NativeSelectOption value="">Choisir un moniteur</NativeSelectOption>
                    <NativeSelectOption v-for="monitor in available" :key="monitor.id" :value="monitor.id">
                        {{ monitor.name }}
                    </NativeSelectOption>
                </NativeSelect>
                <Button type="button" variant="outline" :disabled="toAdd === ''" @click="addMonitor">
                    <Plus /> Ajouter
                </Button>
            </div>
            <p class="text-xs text-muted-foreground">
                Les services sont regroupés par nom de groupe dans l'ordre de cette liste. Les services sans groupe
                s'affichent sans titre.
            </p>
        </section>

        <div class="flex flex-wrap items-center gap-3">
            <Button type="submit" :disabled="form.processing">
                {{ isEdit ? 'Enregistrer' : 'Créer la page' }}
            </Button>
            <Button variant="ghost" as-child><Link href="/status-pages">Annuler</Link></Button>
        </div>
    </form>

    <div v-if="isEdit" class="space-y-8 pt-4">
        <SettingsSection
            title="Annonces"
            description="Prévenez vos utilisateurs d'un incident ou d'une maintenance. Elles s'affichent en haut de la page."
        >
            <div class="space-y-5">
                <form class="space-y-4" @submit.prevent="publish">
                    <FormControl id="announcement-title" label="Titre" :error="announcementErrors.title">
                        <Input id="announcement-title" v-model="announcement.title" required />
                    </FormControl>
                    <FormControl id="announcement-body" label="Message" :error="announcementErrors.body">
                        <Textarea id="announcement-body" v-model="announcement.body" rows="3" />
                    </FormControl>
                    <FormControl id="announcement-kind" label="Type" :error="announcementErrors.kind">
                        <NativeSelect id="announcement-kind" v-model="announcement.kind" class="w-full">
                            <NativeSelectOption v-for="(label, kind) in announcementKinds" :key="kind" :value="kind">
                                {{ label }}
                            </NativeSelectOption>
                        </NativeSelect>
                    </FormControl>
                    <Button type="submit" :disabled="announcement.processing">Publier l'annonce</Button>
                </form>

                <ul v-if="announcements.length" class="divide-y rounded-xl border">
                    <li v-for="row in announcements" :key="row.id" class="space-y-2 p-3">
                        <div class="flex flex-wrap items-center gap-2">
                            <Badge variant="outline" :class="announcementTones[row.kind].badge">{{
                                announcementKinds[row.kind]
                            }}</Badge>
                            <p class="text-sm font-medium">{{ row.title }}</p>
                            <span class="text-xs text-muted-foreground">
                                {{ formatInstant(row.publishedAt) }}
                                <template v-if="row.endedAt"> - close le {{ formatInstant(row.endedAt) }}</template>
                            </span>
                        </div>
                        <p v-if="row.body" class="text-sm whitespace-pre-line text-muted-foreground">{{ row.body }}</p>
                        <div class="flex gap-2">
                            <Button
                                v-if="!row.endedAt"
                                type="button"
                                variant="outline"
                                size="sm"
                                @click="endAnnouncement(row)"
                            >
                                Clore
                            </Button>
                            <Button
                                type="button"
                                variant="ghost"
                                size="sm"
                                class="text-destructive hover:text-destructive"
                                @click="removeAnnouncement(row)"
                            >
                                Supprimer
                            </Button>
                        </div>
                    </li>
                </ul>
                <p v-else class="text-sm text-muted-foreground">Aucune annonce.</p>
            </div>
        </SettingsSection>

        <SettingsSection
            title="Supprimer la page"
            description="La page publique ne sera plus accessible. Les moniteurs ne sont pas supprimés."
            tone="danger"
        >
            <div v-if="!confirmingDeletion">
                <Button type="button" variant="destructive" @click="confirmingDeletion = true"
                    >Supprimer la page</Button
                >
            </div>
            <div v-else class="flex flex-wrap items-center gap-3">
                <span class="text-sm text-muted-foreground">Suppression définitive.</span>
                <Button type="button" variant="destructive" @click="destroy">Confirmer la suppression</Button>
                <Button type="button" variant="ghost" @click="confirmingDeletion = false">Annuler</Button>
            </div>
        </SettingsSection>
    </div>
</template>
