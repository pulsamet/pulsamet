<script setup lang="ts">
import FormControl from '@/components/FormControl.vue';
import { Alert, AlertDescription } from '@/components/ui/alert';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { NativeSelect, NativeSelectOption } from '@/components/ui/native-select';
import { Tabs, TabsContent, TabsList, TabsTrigger } from '@/components/ui/tabs';
import { Textarea } from '@/components/ui/textarea';
import { formatInterval, typeLabels } from '@/lib/monitoring';
import type { MonitorFormOptions, MonitorFormValues, MonitorType } from '@/types/monitoring';
import { Link, router, useForm } from '@inertiajs/vue3';
import { ChevronDown, Plus, Trash2, TriangleAlert } from '@lucide/vue';
import { computed, ref, watch } from 'vue';

const props = defineProps<{
    monitor: MonitorFormValues;
    options: MonitorFormOptions;
    action: string;
    method: 'post' | 'put';
    submitLabel: string;
    cancelHref: string;
}>();

const { id: monitorId, ...initial } = props.monitor;

const form = useForm({
    ...initial,
    accept_side_effects: false,
    auth_password: '',
    auth_token: '',
    auth_value: '',
});

const errors = computed(() => form.errors as Record<string, string | undefined>);

const type = computed(() => form.type);
const authMode = computed(() => form.auth_mode);
const matchesContent = computed(() => form.content_match_mode !== null);
const domainCheckEnabled = computed(() => form.domain_check_enabled);
const isHttp = computed(() => type.value === 'http');
const isHeartbeat = computed(() => type.value === 'heartbeat');
const intervals = computed(() => (isHeartbeat.value ? props.options.heartbeatIntervals : props.options.intervals));
const sideEffectMethods = ['POST', 'PUT', 'PATCH', 'DELETE'];
const hasSideEffects = computed(() => sideEffectMethods.includes(form.method));
const showBody = ref(!['GET', 'HEAD'].includes(props.monitor.method) || (props.monitor.body ?? '') !== '');
const bodyVisible = computed(() => hasSideEffects.value || showBody.value);

const tab = ref(props.monitor.type === 'http' ? 'request' : 'retries');

const retriesTab = {
    value: 'retries',
    label: 'Tentatives',
    fields: ['timeout_seconds', 'max_retries', 'retry_interval_seconds', 'slow_threshold_ms'],
};

const tabs = computed(() =>
    isHttp.value
        ? [
              {
                  value: 'request',
                  label: 'Requête',
                  fields: [
                      'method',
                      'body',
                      'expected_status',
                      'content_match',
                      'max_redirects',
                      'accept_side_effects',
                  ],
              },
              { value: 'auth', label: 'Authentification', fields: ['auth_'] },
              { value: 'headers', label: 'En-têtes', fields: ['headers'] },
              { value: 'assertions', label: 'Vérifications JSON', fields: ['assertions'] },
              retriesTab,
              { value: 'domain', label: 'Domaine et certificat', fields: ['domain_'] },
          ]
        : [retriesTab],
);

const tabsWithErrors = computed(
    () =>
        new Set(
            tabs.value
                .filter((item) =>
                    Object.keys(errors.value).some((key) => item.fields.some((field) => key.startsWith(field))),
                )
                .map((item) => item.value),
        ),
);

const advancedOpen = ref(monitorId !== undefined);

watch(tabsWithErrors, (withErrors) => {
    const [first] = withErrors;

    if (first !== undefined) {
        advancedOpen.value = true;
        tab.value = first;
    }
});

function changeType(type: MonitorType) {
    form.type = type;

    if (!intervals.value.includes(form.interval_seconds)) {
        form.interval_seconds = type === 'heartbeat' ? 86_400 : 60;
    }

    tab.value = type === 'http' ? 'request' : 'retries';
    fillTargetFromSite();
}

const targetHost = computed(() => {
    if (form.type === 'dns') {
        return form.dns_name ?? '';
    }
    if (form.type !== 'http') {
        return form.host ?? '';
    }

    try {
        return new URL(form.url).hostname;
    } catch {
        return '';
    }
});

const suggestedName = computed(() => targetHost.value.replace(/^www\./, ''));

const siteChosen = ref(monitorId !== undefined);

function chooseSite(value: string) {
    siteChosen.value = true;
    form.site_id = toNumber(value);
    fillTargetFromSite();
}

const filledTarget = ref<string | null>(null);

// Une cible vide, ou celle posée ici pour un autre site, est remplaçable : jamais une saisie.
function replaceable(value: string | null | undefined) {
    const target = (value ?? '').trim();

    return /^(https?:\/\/)?$/.test(target) || target === filledTarget.value;
}

function fillTargetFromSite() {
    const domain = props.options.sites.find((site) => site.id === form.site_id)?.domain;

    if (domain === undefined) {
        return;
    }
    if (form.type === 'http' && replaceable(form.url)) {
        form.url = filledTarget.value = `https://${domain}/`;
    } else if (form.type === 'dns' && replaceable(form.dns_name)) {
        form.dns_name = filledTarget.value = domain;
    } else if ((form.type === 'tcp' || form.type === 'icmp') && replaceable(form.host)) {
        form.host = filledTarget.value = domain;
    }
}

watch(suggestedName, (host) => {
    if (siteChosen.value || host === '') {
        return;
    }

    const site = props.options.sites.find((site) => host === site.domain || host.endsWith(`.${site.domain}`));

    if (site !== undefined) {
        form.site_id = site.id;
    }
});

const silent = computed(() => form.channel_ids.length === 0);

function refreshChannels() {
    router.reload({ only: ['options'] });
}

function toNumber(value: string | number): number | null {
    return value === '' || Number.isNaN(Number(value)) ? null : Number(value);
}

const methods = ['GET', 'HEAD', 'POST', 'PUT', 'PATCH', 'DELETE', 'OPTIONS'];
const authModes = [
    { value: 'none', label: 'Aucune' },
    { value: 'basic', label: 'Basic (utilisateur et mot de passe)' },
    { value: 'bearer', label: 'Bearer (jeton)' },
    { value: 'api_key', label: "Clé d'API (header)" },
    { value: 'custom', label: 'Header personnalisé' },
];
const operators = [
    { value: 'exists', label: 'existe' },
    { value: 'not_exists', label: "n'existe pas" },
    { value: 'equals', label: 'est égal à' },
    { value: 'not_equals', label: 'est différent de' },
    { value: 'greater_than', label: 'est supérieur à' },
    { value: 'greater_or_equal', label: 'est supérieur ou égal à' },
    { value: 'less_than', label: 'est inférieur à' },
    { value: 'less_or_equal', label: 'est inférieur ou égal à' },
];
const dnsRecordTypes = ['A', 'AAAA', 'CNAME', 'MX', 'TXT', 'NS'];

const urlPlaceholder = 'https://exemple.com/sante';
const secretHint = 'Secret enregistré, laisser vide pour le conserver';
const secretPlaceholder = computed(() => (form.has_auth_secret ? secretHint : undefined));

function setContentMatchMode(value: string) {
    form.content_match_mode = value === 'present' || value === 'absent' ? value : null;
}

function addHeader() {
    form.headers.push({ name: '', value: '', sensitive: false });
}

function setHeaderValue(index: number, value: string | number) {
    const header = form.headers[index];

    if (header !== undefined) {
        header.value = value === '' && header.has_secret ? null : String(value);
    }
}

function addAssertion() {
    form.assertions.push({ path: '', operator: 'exists', value: '' });
}

function submit() {
    if (form.name.trim() === '') {
        form.name = suggestedName.value;
    }

    form.submit(props.method, props.action, { preserveScroll: true });
}

const tabTrigger =
    'h-auto flex-none rounded-full border-border px-3 py-1 hover:bg-muted data-active:border-primary/40 data-active:bg-primary/10 data-active:text-primary group-data-[variant=default]/tabs-list:data-active:shadow-none dark:data-active:border-primary/40 dark:data-active:bg-primary/15 dark:data-active:text-primary';
const checkbox = 'size-4 accent-primary';
</script>

<template>
    <form class="space-y-6" @submit.prevent="submit">
        <div class="grid gap-5 sm:grid-cols-[10rem_1fr]">
            <FormControl id="type" label="Type" :error="errors.type">
                <NativeSelect
                    id="type"
                    class="w-full"
                    :model-value="form.type"
                    :disabled="monitorId !== undefined"
                    @update:model-value="changeType($event as MonitorType)"
                >
                    <NativeSelectOption v-for="(label, value) in typeLabels" :key="value" :value="value">
                        {{ label }}
                    </NativeSelectOption>
                </NativeSelect>
            </FormControl>
            <FormControl v-if="isHttp" id="url" label="Adresse à surveiller" :error="errors.url">
                <Input
                    id="url"
                    v-model="form.url"
                    type="url"
                    :placeholder="urlPlaceholder"
                    :aria-invalid="errors.url ? true : undefined"
                />
            </FormControl>
            <div v-else-if="type === 'dns'" class="grid gap-5 sm:grid-cols-[1fr_8rem]">
                <FormControl id="dns_name" label="Nom à résoudre" :error="errors.dns_name">
                    <Input
                        id="dns_name"
                        v-model="form.dns_name"
                        placeholder="exemple.com"
                        :aria-invalid="errors.dns_name ? true : undefined"
                    />
                </FormControl>
                <FormControl id="dns_record_type" label="Type" :error="errors.dns_record_type">
                    <NativeSelect id="dns_record_type" v-model="form.dns_record_type" class="w-full">
                        <NativeSelectOption v-for="type in dnsRecordTypes" :key="type" :value="type">
                            {{ type }}
                        </NativeSelectOption>
                    </NativeSelect>
                </FormControl>
            </div>
            <p v-else-if="isHeartbeat" class="text-sm text-muted-foreground sm:self-end sm:pb-2">
                Pulsamet vous donnera une adresse à appeler à la fin de chaque exécution de votre tâche.
            </p>
            <div v-else class="grid gap-5" :class="type === 'tcp' ? 'sm:grid-cols-[1fr_8rem]' : undefined">
                <FormControl id="host" label="Hôte" :error="errors.host">
                    <Input
                        id="host"
                        v-model="form.host"
                        placeholder="exemple.com"
                        :aria-invalid="errors.host ? true : undefined"
                    />
                </FormControl>
                <FormControl v-if="type === 'tcp'" id="port" label="Port" :error="errors.port">
                    <Input
                        id="port"
                        type="number"
                        min="1"
                        max="65535"
                        :model-value="form.port ?? ''"
                        :aria-invalid="errors.port ? true : undefined"
                        @update:model-value="form.port = toNumber($event)"
                    />
                </FormControl>
            </div>
        </div>

        <template v-if="type === 'dns'">
            <FormControl
                id="dns_expected"
                label="Valeur attendue"
                :error="errors.dns_expected"
                hint="Optionnel : laissez vide pour vérifier seulement que le nom se résout."
            >
                <Input id="dns_expected" v-model="form.dns_expected" class="font-mono" />
            </FormControl>
            <FormControl
                v-if="options.customResolvers"
                id="dns_resolver"
                label="Résolveur DNS"
                :error="errors.dns_resolver"
                hint="Optionnel : adresse IP d'un résolveur. Par défaut, celui du serveur."
            >
                <Input id="dns_resolver" v-model="form.dns_resolver" placeholder="1.1.1.1" />
            </FormControl>
        </template>

        <div class="grid gap-5 sm:grid-cols-2">
            <FormControl
                id="name"
                label="Nom"
                :error="errors.name"
                :hint="
                    isHeartbeat
                        ? 'Il apparaît dans les alertes, par exemple « Sauvegarde de la nuit ».'
                        : 'Laissez vide pour reprendre le nom de domaine.'
                "
            >
                <Input
                    id="name"
                    v-model="form.name"
                    :required="isHeartbeat"
                    :placeholder="suggestedName"
                    :aria-invalid="errors.name ? true : undefined"
                />
            </FormControl>
            <FormControl
                id="site_id"
                label="Site"
                :error="errors.site_id"
                :hint="
                    options.allowSiteless ? 'Optionnel : un moniteur peut ne pas être rattaché à un site.' : undefined
                "
            >
                <NativeSelect
                    id="site_id"
                    class="w-full"
                    :model-value="form.site_id ?? ''"
                    :aria-invalid="errors.site_id ? true : undefined"
                    @update:model-value="chooseSite($event as string)"
                >
                    <NativeSelectOption v-if="options.allowSiteless" value="">Aucun site</NativeSelectOption>
                    <NativeSelectOption v-else value="" disabled>Choisir un site</NativeSelectOption>
                    <NativeSelectOption v-for="site in options.sites" :key="site.id" :value="site.id">
                        {{ site.name }}
                    </NativeSelectOption>
                </NativeSelect>
            </FormControl>
            <FormControl
                id="interval_seconds"
                :label="isHeartbeat ? 'La tâche s\'exécute' : 'Fréquence des vérifications'"
                :error="errors.interval_seconds"
            >
                <NativeSelect
                    id="interval_seconds"
                    class="w-full"
                    :model-value="form.interval_seconds"
                    @update:model-value="form.interval_seconds = Number($event)"
                >
                    <NativeSelectOption v-for="seconds in intervals" :key="seconds" :value="seconds">
                        Toutes les {{ formatInterval(seconds) }}
                    </NativeSelectOption>
                </NativeSelect>
            </FormControl>
            <FormControl
                v-if="isHeartbeat"
                id="heartbeat_grace_minutes"
                label="Délai de grâce (minutes)"
                :error="errors.heartbeat_grace_minutes"
                hint="Temps laissé à la tâche avant de la considérer en retard."
            >
                <Input
                    id="heartbeat_grace_minutes"
                    type="number"
                    min="1"
                    max="1440"
                    :model-value="form.heartbeat_grace_minutes"
                    :aria-invalid="errors.heartbeat_grace_minutes ? true : undefined"
                    @update:model-value="form.heartbeat_grace_minutes = Number($event)"
                />
            </FormControl>
        </div>

        <fieldset class="space-y-2">
            <legend class="mb-1 text-sm font-medium">Alertes en cas de panne</legend>
            <label v-for="channel in options.channels" :key="channel.id" class="flex items-center gap-2 text-sm">
                <input v-model="form.channel_ids" type="checkbox" :value="channel.id" :class="checkbox" />
                {{ channel.name }}
                <span class="text-muted-foreground"
                    >({{ channel.type }}{{ channel.enabled ? '' : ', désactivé' }})</span
                >
            </label>
            <p v-if="errors.channel_ids" class="text-sm text-destructive">{{ errors.channel_ids }}</p>
            <Alert v-if="silent" class="border-chart-3/40">
                <TriangleAlert />
                <AlertDescription>
                    <p>
                        Personne ne sera prévenu si ce moniteur tombe en panne.
                        <template v-if="!options.channels.length">
                            <a
                                href="/monitor-channels"
                                target="_blank"
                                class="text-primary underline-offset-4 hover:underline"
                            >
                                Ajouter un canal dans un nouvel onglet</a
                            >, puis
                            <button
                                type="button"
                                class="text-primary underline-offset-4 hover:underline"
                                @click="refreshChannels"
                            >
                                actualiser cette liste
                            </button>
                            : votre saisie est conservée.
                        </template>
                    </p>
                </AlertDescription>
            </Alert>
        </fieldset>

        <div v-if="!isHeartbeat" class="space-y-5 border-t pt-5">
            <button
                type="button"
                class="flex items-center gap-1.5 text-sm font-medium"
                :aria-expanded="advancedOpen"
                aria-controls="monitor-advanced"
                @click="advancedOpen = !advancedOpen"
            >
                <ChevronDown class="size-4 transition-transform" :class="advancedOpen ? undefined : '-rotate-90'" />
                Options avancées
            </button>

            <Tabs v-show="advancedOpen" id="monitor-advanced" v-model="tab" class="gap-5">
                <TabsList
                    v-if="tabs.length > 1"
                    class="h-auto! w-full flex-wrap justify-start gap-2 bg-transparent p-0"
                    aria-label="Options avancées"
                >
                    <TabsTrigger v-for="item in tabs" :key="item.value" :value="item.value" :class="tabTrigger">
                        {{ item.label }}
                        <span
                            v-if="tabsWithErrors.has(item.value)"
                            class="size-1.5 rounded-full bg-destructive"
                            role="img"
                            aria-label="Erreurs de validation"
                        />
                    </TabsTrigger>
                </TabsList>

                <TabsContent v-if="isHttp" value="request" class="space-y-5">
                    <FormControl id="method" class="sm:w-40" label="Méthode" :error="errors.method">
                        <NativeSelect id="method" v-model="form.method" class="w-full">
                            <NativeSelectOption v-for="method in methods" :key="method" :value="method">
                                {{ method }}
                            </NativeSelectOption>
                        </NativeSelect>
                    </FormControl>

                    <Alert v-if="hasSideEffects" class="border-chart-3/40">
                        <TriangleAlert />
                        <AlertDescription class="space-y-3">
                            <p>
                                Cette méthode peut modifier des données à chaque contrôle, test manuel et nouvelle
                                tentative. Préférez un endpoint de santé sans effet de bord.
                            </p>
                            <label class="flex items-center gap-2 text-foreground">
                                <input v-model="form.accept_side_effects" type="checkbox" :class="checkbox" />
                                J'ai compris les risques et j'accepte les effets de bord
                            </label>
                            <p v-if="errors.accept_side_effects" class="text-destructive">
                                {{ errors.accept_side_effects }}
                            </p>
                        </AlertDescription>
                    </Alert>

                    <FormControl v-if="bodyVisible" id="body" label="Corps de la requête" :error="errors.body">
                        <Textarea id="body" v-model="form.body" rows="5" class="font-mono" />
                    </FormControl>
                    <button
                        v-else
                        type="button"
                        class="text-sm text-primary underline-offset-4 hover:underline"
                        @click="showBody = true"
                    >
                        Ajouter un corps de requête
                    </button>

                    <div class="grid gap-5 sm:grid-cols-2">
                        <FormControl
                            id="expected_status"
                            label="Codes de statut attendus"
                            :error="errors.expected_status"
                            hint="Plages et valeurs séparées par des virgules, par exemple 200-299, 301."
                        >
                            <Input
                                id="expected_status"
                                v-model="form.expected_status"
                                :aria-invalid="errors.expected_status ? true : undefined"
                            />
                        </FormControl>
                        <FormControl
                            id="max_redirects"
                            label="Redirections maximum"
                            :error="errors.max_redirects"
                            hint="0 pour ne pas suivre les redirections."
                        >
                            <Input
                                id="max_redirects"
                                type="number"
                                min="0"
                                :model-value="form.max_redirects"
                                :aria-invalid="errors.max_redirects ? true : undefined"
                                @update:model-value="form.max_redirects = toNumber($event) ?? 0"
                            />
                        </FormControl>
                        <FormControl
                            id="content_match_mode"
                            label="Contenu de la réponse"
                            :error="errors.content_match_mode"
                        >
                            <NativeSelect
                                id="content_match_mode"
                                class="w-full"
                                :model-value="form.content_match_mode ?? ''"
                                @update:model-value="setContentMatchMode($event as string)"
                            >
                                <NativeSelectOption value="">Ne pas vérifier</NativeSelectOption>
                                <NativeSelectOption value="present">Doit contenir le texte</NativeSelectOption>
                                <NativeSelectOption value="absent">Ne doit pas contenir le texte</NativeSelectOption>
                            </NativeSelect>
                        </FormControl>
                        <FormControl
                            v-if="matchesContent"
                            id="content_match_text"
                            label="Texte recherché"
                            :error="errors.content_match_text"
                        >
                            <Input
                                id="content_match_text"
                                v-model="form.content_match_text"
                                :aria-invalid="errors.content_match_text ? true : undefined"
                            />
                        </FormControl>
                    </div>
                </TabsContent>

                <TabsContent v-if="isHttp" value="auth" class="space-y-5">
                    <FormControl id="auth_mode" label="Mode d'authentification" :error="errors.auth_mode">
                        <NativeSelect id="auth_mode" v-model="form.auth_mode" class="w-full sm:w-80">
                            <NativeSelectOption v-for="mode in authModes" :key="mode.value" :value="mode.value">
                                {{ mode.label }}
                            </NativeSelectOption>
                        </NativeSelect>
                    </FormControl>

                    <div v-if="authMode === 'basic'" class="grid gap-5 sm:grid-cols-2">
                        <FormControl id="auth_username" label="Utilisateur" :error="errors.auth_username">
                            <Input id="auth_username" v-model="form.auth_username" autocomplete="off" />
                        </FormControl>
                        <FormControl id="auth_password" label="Mot de passe" :error="errors.auth_password">
                            <Input
                                id="auth_password"
                                v-model="form.auth_password"
                                type="password"
                                autocomplete="new-password"
                                :placeholder="secretPlaceholder"
                            />
                        </FormControl>
                    </div>

                    <FormControl v-if="authMode === 'bearer'" id="auth_token" label="Jeton" :error="errors.auth_token">
                        <Input
                            id="auth_token"
                            v-model="form.auth_token"
                            type="password"
                            autocomplete="new-password"
                            :placeholder="secretPlaceholder"
                        />
                    </FormControl>

                    <div v-if="authMode === 'api_key' || authMode === 'custom'" class="grid gap-5 sm:grid-cols-2">
                        <FormControl id="auth_header" label="Nom du header" :error="errors.auth_header">
                            <Input id="auth_header" v-model="form.auth_header" autocomplete="off" />
                        </FormControl>
                        <FormControl id="auth_value" label="Valeur" :error="errors.auth_value">
                            <Input
                                id="auth_value"
                                v-model="form.auth_value"
                                type="password"
                                autocomplete="new-password"
                                :placeholder="secretPlaceholder"
                            />
                        </FormControl>
                    </div>

                    <p v-if="authMode !== 'none'" class="text-sm text-muted-foreground">
                        Les secrets sont chiffrés et ne sont jamais réaffichés.
                    </p>
                </TabsContent>

                <TabsContent v-if="isHttp" value="headers" class="space-y-4">
                    <p class="text-sm text-muted-foreground">
                        Cochez « Sensible » pour masquer la valeur : elle sera chiffrée et jamais réaffichée.
                    </p>
                    <ul v-if="form.headers.length" class="space-y-3">
                        <li v-for="(header, index) in form.headers" :key="index" class="space-y-1">
                            <div class="flex flex-wrap items-center gap-2 sm:flex-nowrap">
                                <Input
                                    v-model="header.name"
                                    placeholder="Nom"
                                    :aria-label="`Nom de l'en-tête ${index + 1}`"
                                    :aria-invalid="errors[`headers.${index}.name`] ? true : undefined"
                                    class="sm:w-56"
                                />
                                <Input
                                    :model-value="header.value ?? ''"
                                    :type="header.sensitive ? 'password' : 'text'"
                                    :placeholder="header.has_secret ? secretHint : 'Valeur'"
                                    :aria-label="`Valeur de l'en-tête ${index + 1}`"
                                    :aria-invalid="errors[`headers.${index}.value`] ? true : undefined"
                                    autocomplete="off"
                                    @update:model-value="setHeaderValue(index, $event)"
                                />
                                <label class="flex items-center gap-1.5 text-sm whitespace-nowrap">
                                    <input v-model="header.sensitive" type="checkbox" :class="checkbox" />
                                    Sensible
                                </label>
                                <Button
                                    type="button"
                                    variant="ghost"
                                    size="icon-sm"
                                    :aria-label="`Supprimer l'en-tête ${index + 1}`"
                                    @click="form.headers.splice(index, 1)"
                                >
                                    <Trash2 />
                                </Button>
                            </div>
                            <p v-if="errors[`headers.${index}.name`]" class="text-sm text-destructive">
                                {{ errors[`headers.${index}.name`] }}
                            </p>
                            <p v-if="errors[`headers.${index}.value`]" class="text-sm text-destructive">
                                {{ errors[`headers.${index}.value`] }}
                            </p>
                        </li>
                    </ul>
                    <p v-if="errors.headers" class="text-sm text-destructive">{{ errors.headers }}</p>
                    <Button type="button" variant="outline" @click="addHeader"><Plus /> Ajouter un en-tête</Button>
                </TabsContent>

                <TabsContent v-if="isHttp" value="assertions" class="space-y-4">
                    <p class="text-sm text-muted-foreground">
                        Vérifiez des valeurs dans une réponse JSON, par exemple
                        <code class="font-mono">data.status</code>.
                    </p>
                    <ul v-if="form.assertions.length" class="space-y-3">
                        <li v-for="(assertion, index) in form.assertions" :key="index" class="space-y-1">
                            <div class="flex flex-wrap items-center gap-2 sm:flex-nowrap">
                                <Input
                                    v-model="assertion.path"
                                    placeholder="Chemin JSON"
                                    :aria-label="`Chemin de la vérification ${index + 1}`"
                                    :aria-invalid="errors[`assertions.${index}.path`] ? true : undefined"
                                    class="font-mono sm:w-56"
                                />
                                <NativeSelect
                                    v-model="assertion.operator"
                                    :aria-label="`Opérateur de la vérification ${index + 1}`"
                                    :aria-invalid="errors[`assertions.${index}.operator`] ? true : undefined"
                                    class="sm:w-60"
                                >
                                    <NativeSelectOption
                                        v-for="operator in operators"
                                        :key="operator.value"
                                        :value="operator.value"
                                    >
                                        {{ operator.label }}
                                    </NativeSelectOption>
                                </NativeSelect>
                                <Input
                                    v-if="!['exists', 'not_exists'].includes(assertion.operator)"
                                    :model-value="assertion.value ?? ''"
                                    placeholder="Valeur"
                                    :aria-label="`Valeur de la vérification ${index + 1}`"
                                    :aria-invalid="errors[`assertions.${index}.value`] ? true : undefined"
                                    @update:model-value="assertion.value = String($event)"
                                />
                                <Button
                                    type="button"
                                    variant="ghost"
                                    size="icon-sm"
                                    :aria-label="`Supprimer la vérification ${index + 1}`"
                                    @click="form.assertions.splice(index, 1)"
                                >
                                    <Trash2 />
                                </Button>
                            </div>
                            <template v-for="field in ['path', 'operator', 'value']" :key="field">
                                <p v-if="errors[`assertions.${index}.${field}`]" class="text-sm text-destructive">
                                    {{ errors[`assertions.${index}.${field}`] }}
                                </p>
                            </template>
                        </li>
                    </ul>
                    <p v-if="errors.assertions" class="text-sm text-destructive">{{ errors.assertions }}</p>
                    <Button type="button" variant="outline" @click="addAssertion"
                        ><Plus /> Ajouter une vérification</Button
                    >
                </TabsContent>

                <TabsContent value="retries" class="space-y-5">
                    <div class="grid gap-5 sm:grid-cols-2">
                        <FormControl
                            id="timeout_seconds"
                            label="Temps d'attente maximum (secondes)"
                            :error="errors.timeout_seconds"
                        >
                            <Input
                                id="timeout_seconds"
                                type="number"
                                min="1"
                                :model-value="form.timeout_seconds"
                                :aria-invalid="errors.timeout_seconds ? true : undefined"
                                @update:model-value="form.timeout_seconds = toNumber($event) ?? 0"
                            />
                        </FormControl>
                        <FormControl
                            id="max_retries"
                            label="Nouvelles tentatives avant panne"
                            :error="errors.max_retries"
                            hint="Une panne n'est confirmée qu'après ces tentatives."
                        >
                            <Input
                                id="max_retries"
                                type="number"
                                min="0"
                                :model-value="form.max_retries"
                                :aria-invalid="errors.max_retries ? true : undefined"
                                @update:model-value="form.max_retries = toNumber($event) ?? 0"
                            />
                        </FormControl>
                        <FormControl
                            id="retry_interval_seconds"
                            label="Délai entre deux tentatives (secondes)"
                            :error="errors.retry_interval_seconds"
                        >
                            <Input
                                id="retry_interval_seconds"
                                type="number"
                                min="1"
                                :model-value="form.retry_interval_seconds"
                                :aria-invalid="errors.retry_interval_seconds ? true : undefined"
                                @update:model-value="form.retry_interval_seconds = toNumber($event) ?? 0"
                            />
                        </FormControl>
                        <FormControl
                            id="slow_threshold_ms"
                            label="Alerter si le temps de réponse dépasse (ms)"
                            :error="errors.slow_threshold_ms"
                            hint="Laissez vide pour ne pas alerter sur la lenteur."
                        >
                            <Input
                                id="slow_threshold_ms"
                                type="number"
                                min="50"
                                max="60000"
                                :model-value="form.slow_threshold_ms ?? ''"
                                :aria-invalid="errors.slow_threshold_ms ? true : undefined"
                                @update:model-value="form.slow_threshold_ms = toNumber($event)"
                            />
                        </FormControl>
                    </div>
                </TabsContent>

                <TabsContent v-if="isHttp" value="domain" class="space-y-5">
                    <label class="flex items-center gap-2 text-sm">
                        <input v-model="form.domain_check_enabled" type="checkbox" :class="checkbox" />
                        Surveiller l'expiration du nom de domaine et du certificat SSL
                    </label>
                    <FormControl
                        v-if="domainCheckEnabled"
                        id="domain_thresholds"
                        label="Seuils d'alerte (jours avant expiration)"
                        :error="errors.domain_thresholds"
                        hint="Valeurs séparées par des virgules, par exemple 30, 15, 7, 3, 1."
                    >
                        <Input
                            id="domain_thresholds"
                            v-model="form.domain_thresholds"
                            :aria-invalid="errors.domain_thresholds ? true : undefined"
                        />
                    </FormControl>
                    <p v-if="errors.domain_check_enabled" class="text-sm text-destructive">
                        {{ errors.domain_check_enabled }}
                    </p>
                </TabsContent>
            </Tabs>
        </div>

        <div class="flex gap-3 border-t pt-6">
            <Button type="submit" :disabled="form.processing">{{ submitLabel }}</Button>
            <Button as-child variant="ghost">
                <Link :href="cancelHref">Annuler</Link>
            </Button>
        </div>
    </form>
</template>
