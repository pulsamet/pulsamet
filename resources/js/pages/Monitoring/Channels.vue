<script setup lang="ts">
import CodeBlock from '@/components/CodeBlock.vue';
import EmptyState from '@/components/EmptyState.vue';
import FormControl from '@/components/FormControl.vue';
import { Alert, AlertDescription } from '@/components/ui/alert';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { NativeSelect, NativeSelectOption } from '@/components/ui/native-select';
import { Sheet, SheetContent, SheetDescription, SheetFooter, SheetHeader, SheetTitle } from '@/components/ui/sheet';
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/table';
import { Textarea } from '@/components/ui/textarea';
import AppLayout from '@/layouts/AppLayout.vue';
import type { ChannelType, MonitorChannel } from '@/types/monitoring';
import { router, useForm } from '@inertiajs/vue3';
import { Plus, TriangleAlert } from '@lucide/vue';
import { computed, ref } from 'vue';

defineOptions({ layout: AppLayout });

defineProps<{ channels: MonitorChannel[]; newSigningSecret: string | null }>();

const channelTypes: { value: ChannelType; label: string }[] = [
    { value: 'email', label: 'E-mail' },
    { value: 'discord', label: 'Discord' },
    { value: 'telegram', label: 'Telegram' },
    { value: 'slack', label: 'Slack' },
    { value: 'webhook', label: 'Webhook' },
    { value: 'ntfy', label: 'ntfy' },
    { value: 'gotify', label: 'Gotify' },
    { value: 'teams', label: 'Microsoft Teams' },
    { value: 'pushover', label: 'Pushover' },
];

const urlFields: Partial<Record<ChannelType, { label: string; help?: string }>> = {
    discord: { label: 'URL du webhook' },
    slack: { label: 'URL du webhook' },
    webhook: { label: 'URL du webhook' },
    ntfy: { label: 'Adresse du sujet', help: 'Par exemple https://ntfy.sh/mon-sujet, ou le sujet de votre serveur.' },
    gotify: { label: 'Adresse du serveur', help: 'Par exemple https://gotify.exemple.fr.' },
    teams: {
        label: 'Adresse du webhook',
        help: 'Créez un webhook dans le canal Teams (Workflows) et collez son adresse.',
    },
};

const tokenFields: Partial<Record<ChannelType, { label: string; help?: string; optional?: boolean }>> = {
    telegram: { label: 'Jeton du bot' },
    ntfy: {
        label: "Jeton d'accès (facultatif)",
        help: 'Nécessaire seulement si le sujet est protégé.',
        optional: true,
    },
    gotify: { label: "Jeton d'application" },
    pushover: { label: "Jeton d'application" },
};

const verificationExample = `X-Pulsamet-Signature: v1=<hex>
<hex> = HMAC-SHA256(secret, "{timestamp}.{corps}")`;

const blank = {
    name: '',
    type: 'email' as ChannelType,
    recipients: '',
    webhook_url: '',
    bot_token: '',
    chat_id: '',
    regenerate_secret: false,
    enabled: true,
    is_default: true,
    weekly_digest: true,
};

const form = useForm({ ...blank });
const editing = ref<MonitorChannel | null>(null);
const open = ref(false);
const confirmingDeletion = ref<number | null>(null);

const errors = computed(() => form.errors as Record<string, string | undefined>);
const urlField = computed(() => urlFields[form.type]);
const tokenField = computed(() => tokenFields[form.type]);
const urlHint = computed(
    () =>
        [urlField.value?.help, editing.value ? "Laissez vide pour conserver l'adresse actuelle." : undefined]
            .filter(Boolean)
            .join(' ') || undefined,
);
const tokenHint = computed(
    () =>
        [tokenField.value?.help, editing.value ? 'Laissez vide pour conserver le jeton actuel.' : undefined]
            .filter(Boolean)
            .join(' ') || undefined,
);

function openCreate() {
    editing.value = null;
    form.defaults({ ...blank });
    form.reset();
    form.clearErrors();
    open.value = true;
}

function openEdit(channel: MonitorChannel) {
    editing.value = channel;
    form.defaults({
        ...blank,
        name: channel.name,
        type: channel.type,
        enabled: channel.enabled,
        is_default: channel.isDefault,
        weekly_digest: channel.weeklyDigest,
    });
    form.reset();
    form.clearErrors();
    open.value = true;
}

function submit() {
    const options = { preserveScroll: true, onSuccess: () => (open.value = false) };

    if (editing.value) {
        form.put(`/monitor-channels/${editing.value.id}`, options);
    } else {
        form.post('/monitor-channels', options);
    }
}

function test(channel: MonitorChannel) {
    router.post(`/monitor-channels/${channel.id}/test`, {}, { preserveScroll: true });
}

function destroy(channel: MonitorChannel) {
    router.delete(`/monitor-channels/${channel.id}`, {
        preserveScroll: true,
        onSuccess: () => (confirmingDeletion.value = null),
    });
}

const checkbox = 'size-4 accent-primary';
</script>

<template>
    <header class="flex items-center justify-between gap-4">
        <div>
            <h1 class="text-xl font-semibold tracking-tight">Canaux d'alerte</h1>
            <p class="text-sm text-muted-foreground">
                Choisissez où envoyer les alertes de panne et de rétablissement.
            </p>
        </div>
        <Button type="button" @click="openCreate"><Plus /> Ajouter un canal</Button>
    </header>

    <Alert v-if="newSigningSecret" class="border-chart-3/40">
        <TriangleAlert />
        <AlertDescription class="space-y-3">
            <p class="font-medium text-foreground">
                Copiez ce secret de signature maintenant : il ne sera plus affiché.
            </p>
            <CodeBlock :code="newSigningSecret" />
            <div class="space-y-2 text-muted-foreground">
                <p>
                    Chaque requête contient les en-têtes <code class="font-mono">X-Pulsamet-Event</code>,
                    <code class="font-mono">X-Pulsamet-Event-Id</code>,
                    <code class="font-mono">X-Pulsamet-Timestamp</code> et
                    <code class="font-mono">X-Pulsamet-Signature</code>. Pour vérifier l'authenticité d'un envoi,
                    calculez le HMAC-SHA256 hexadécimal de <code class="font-mono">{timestamp}.{corps}</code> avec ce
                    secret, puis comparez-le à la valeur après <code class="font-mono">v1=</code>.
                </p>
                <CodeBlock :code="verificationExample" />
            </div>
        </AlertDescription>
    </Alert>

    <EmptyState
        v-if="!channels.length"
        title="Aucun canal d'alerte"
        description="Ajoutez un canal pour être prévenu quand un moniteur tombe en panne."
    >
        <Button type="button" @click="openCreate"><Plus /> Ajouter un canal</Button>
    </EmptyState>

    <div v-else class="overflow-x-auto rounded-xl border">
        <Table>
            <TableHeader>
                <TableRow>
                    <TableHead class="pl-4">Nom</TableHead>
                    <TableHead>Type</TableHead>
                    <TableHead>Destination</TableHead>
                    <TableHead>État</TableHead>
                    <TableHead class="pr-4"><span class="sr-only">Actions</span></TableHead>
                </TableRow>
            </TableHeader>
            <TableBody>
                <TableRow v-for="channel in channels" :key="channel.id">
                    <TableCell class="pl-4 font-medium">{{ channel.name }}</TableCell>
                    <TableCell>{{ channel.typeLabel }}</TableCell>
                    <TableCell class="max-w-64 truncate font-mono text-xs text-muted-foreground">
                        {{ channel.hint }}
                    </TableCell>
                    <TableCell>
                        <div class="flex flex-wrap gap-1.5">
                            <Badge :variant="channel.enabled ? 'secondary' : 'outline'">
                                {{ channel.enabled ? 'Actif' : 'Désactivé' }}
                            </Badge>
                            <Badge v-if="channel.isDefault" variant="outline">Par défaut</Badge>
                            <Badge v-if="channel.weeklyDigest" variant="outline">Résumé hebdo</Badge>
                            <Badge v-if="channel.hasSigningSecret" variant="outline">Signé</Badge>
                            <Badge v-if="channel.importBatchId" variant="outline">Importé</Badge>
                        </div>
                    </TableCell>
                    <TableCell class="pr-4">
                        <div
                            v-if="confirmingDeletion !== channel.id"
                            class="flex flex-wrap items-center justify-end gap-2"
                        >
                            <Button type="button" variant="outline" size="sm" @click="test(channel)">Tester</Button>
                            <Button type="button" variant="outline" size="sm" @click="openEdit(channel)">
                                Modifier
                            </Button>
                            <Button
                                type="button"
                                variant="ghost"
                                size="sm"
                                class="text-destructive hover:text-destructive"
                                @click="confirmingDeletion = channel.id"
                            >
                                Supprimer
                            </Button>
                        </div>
                        <div v-else class="flex flex-wrap items-center justify-end gap-2">
                            <span class="text-sm text-muted-foreground">Suppression définitive.</span>
                            <Button type="button" variant="destructive" size="sm" @click="destroy(channel)">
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
                    <SheetTitle>{{ editing ? `Modifier ${editing.name}` : 'Ajouter un canal' }}</SheetTitle>
                    <SheetDescription> Les secrets enregistrés ne sont jamais réaffichés. </SheetDescription>
                </SheetHeader>

                <div class="space-y-4 px-4">
                    <FormControl id="channel-name" label="Nom" :error="errors.name">
                        <Input id="channel-name" v-model="form.name" required />
                    </FormControl>

                    <FormControl id="channel-type" label="Type" :error="errors.type">
                        <NativeSelect id="channel-type" v-model="form.type" class="w-full">
                            <NativeSelectOption v-for="type in channelTypes" :key="type.value" :value="type.value">
                                {{ type.label }}
                            </NativeSelectOption>
                        </NativeSelect>
                    </FormControl>

                    <FormControl
                        v-if="form.type === 'email'"
                        id="channel-recipients"
                        label="Destinataires"
                        :error="errors.recipients"
                        :hint="
                            editing
                                ? 'Séparez les adresses par une virgule. Laissez vide pour conserver les destinataires actuels.'
                                : 'Séparez les adresses par une virgule.'
                        "
                    >
                        <Textarea
                            id="channel-recipients"
                            v-model="form.recipients"
                            rows="2"
                            placeholder="a@exemple.fr, b@exemple.fr"
                        />
                    </FormControl>

                    <FormControl
                        v-if="urlField"
                        id="channel-webhook-url"
                        :label="urlField.label"
                        :error="errors.webhook_url"
                        :hint="urlHint"
                    >
                        <Input
                            id="channel-webhook-url"
                            v-model="form.webhook_url"
                            type="url"
                            autocomplete="off"
                            :required="!editing"
                        />
                    </FormControl>

                    <FormControl
                        v-if="tokenField"
                        id="channel-bot-token"
                        :label="tokenField.label"
                        :error="errors.bot_token"
                        :hint="tokenHint"
                    >
                        <Input
                            id="channel-bot-token"
                            v-model="form.bot_token"
                            type="password"
                            autocomplete="off"
                            :required="!editing && !tokenField.optional"
                        />
                    </FormControl>

                    <FormControl
                        v-if="form.type === 'telegram' || form.type === 'pushover'"
                        id="channel-chat-id"
                        :label="form.type === 'telegram' ? 'Identifiant du chat' : 'Clé d\'utilisateur ou de groupe'"
                        :error="errors.chat_id"
                        :hint="
                            editing && form.type === 'pushover'
                                ? 'Laissez vide pour conserver la clé actuelle.'
                                : undefined
                        "
                    >
                        <Input
                            id="channel-chat-id"
                            v-model="form.chat_id"
                            autocomplete="off"
                            :required="!editing || form.type === 'telegram'"
                        />
                    </FormControl>

                    <label v-if="form.type === 'webhook'" class="flex items-start gap-2 text-sm">
                        <input v-model="form.regenerate_secret" type="checkbox" :class="[checkbox, 'mt-0.5']" />
                        <span>
                            {{ editing ? 'Régénérer le secret de signature' : 'Générer un secret de signature' }}
                            <span class="block text-xs text-muted-foreground">
                                Le secret est affiché une seule fois après l'enregistrement.
                            </span>
                        </span>
                    </label>

                    <label class="flex items-center gap-2 text-sm">
                        <input v-model="form.enabled" type="checkbox" :class="checkbox" />
                        Canal actif
                    </label>
                    <label class="flex items-center gap-2 text-sm">
                        <input v-model="form.is_default" type="checkbox" :class="checkbox" />
                        Appliqué par défaut aux nouveaux moniteurs
                    </label>
                    <label
                        v-if="form.type === 'email' || form.type === 'discord'"
                        class="flex items-center gap-2 text-sm"
                    >
                        <input v-model="form.weekly_digest" type="checkbox" :class="checkbox" />
                        Recevoir le résumé hebdomadaire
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
