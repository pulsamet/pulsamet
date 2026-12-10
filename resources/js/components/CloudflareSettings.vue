<script setup lang="ts">
import { Alert, AlertDescription } from '@/components/ui/alert';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Field, FieldDescription, FieldError, FieldLabel } from '@/components/ui/field';
import { Input } from '@/components/ui/input';
import { Textarea } from '@/components/ui/textarea';
import type { CloudflareCheck, CloudflareMetric, CloudflareState, CloudflareStatus } from '@/types';
import { useForm } from '@inertiajs/vue3';
import { TriangleAlert } from '@lucide/vue';
import { computed, ref } from 'vue';

const props = defineProps<{
    siteId: number;
    timezone: string;
    state: CloudflareState | null;
    check: CloudflareCheck | null;
}>();

const form = useForm({ token: '', zone_id: '', excluded_hosts: '' });
const replacing = ref(false);
const confirming = ref<'disconnect' | 'history' | null>(null);

const url = (resource: string) => `/sites/${props.siteId}/${resource}`;
const connected = computed(() => props.state?.connected === true);

const statusLabels: Record<CloudflareStatus, string> = {
    synchronisation: 'Synchronisation en cours',
    actif: 'Actif',
    en_retard: 'Dernière synchronisation en retard',
    a_reconnecter: 'À reconnecter',
    deconnecte: 'Déconnecté',
};

const metricLabels: Record<CloudflareMetric['metric'], string> = {
    requests: 'Requêtes',
    bytes: 'Octets servis',
    cache: 'Statut de cache',
    status: 'Codes HTTP',
    country: 'Pays',
    action: 'Événements de sécurité',
};

const availabilityLabels: Record<CloudflareMetric['availability'], string> = {
    available: 'Disponible',
    estimated: 'Disponible, estimé en cas de fort trafic',
    unavailable: 'Indisponible avec ce forfait',
};

function format(value: string | null) {
    if (value === null) {
        return 'Jamais';
    }

    return new Date(value).toLocaleString('fr-FR', {
        dateStyle: 'medium',
        timeStyle: 'short',
        timeZone: props.timezone,
    });
}

function test() {
    form.post(url('cloudflare-check'), { preserveScroll: true });
}

function submit(method: 'post' | 'put') {
    form.submit(method, url('cloudflare-connection'), {
        preserveScroll: true,
        onSuccess: () => {
            form.reset();
            replacing.value = false;
        },
    });
}

function remove(resource: 'cloudflare-connection' | 'cloudflare-history') {
    form.delete(url(resource), {
        preserveScroll: true,
        onSuccess: () => (confirming.value = null),
    });
}
</script>

<template>
    <div class="space-y-5">
        <p class="text-sm text-muted-foreground">
            Connectez Cloudflare pour consulter vos statistiques réseau et de sécurité sans modifier votre
            configuration.
        </p>

        <Alert v-if="state?.status === 'a_reconnecter'" variant="destructive" role="alert">
            <TriangleAlert />
            <AlertDescription>
                Cloudflare refuse le token (révoqué, expiré ou sans permission). La synchronisation est arrêtée :
                remplacez le token pour la reprendre.
            </AlertDescription>
        </Alert>

        <div v-if="state" class="space-y-3 text-sm">
            <p class="flex flex-wrap items-center gap-2">
                <Badge
                    :variant="
                        state.status === 'actif'
                            ? 'secondary'
                            : state.status === 'a_reconnecter'
                              ? 'destructive'
                              : 'outline'
                    "
                >
                    {{ statusLabels[state.status] }}
                </Badge>
                <span v-if="state.zoneName" class="font-mono">{{ state.zoneName }}</span>
                <span v-if="state.plan" class="text-muted-foreground">{{ state.plan }}</span>
            </p>
            <dl class="grid gap-x-6 gap-y-1 sm:grid-cols-[12rem_1fr]">
                <dt class="text-muted-foreground">Dernière synchronisation</dt>
                <dd>{{ format(state.lastSuccessAt) }}</dd>
                <dt class="text-muted-foreground">Période importée</dt>
                <dd>
                    <template v-if="state.coverage.from && state.coverage.until">
                        du {{ format(state.coverage.from) }} au {{ format(state.coverage.until) }}
                    </template>
                    <template v-else>Rien pour l'instant</template>
                </dd>
                <template v-if="state.hostnames.length">
                    <dt class="text-muted-foreground">Hostnames importés</dt>
                    <dd class="font-mono break-words">{{ state.hostnames.join(', ') }}</dd>
                </template>
                <template v-if="state.ignoredHosts.length">
                    <dt class="text-muted-foreground">Hors de la zone, ignorés</dt>
                    <dd class="font-mono break-words">{{ state.ignoredHosts.join(', ') }}</dd>
                </template>
                <template v-if="connected && state.credentialHint">
                    <dt class="text-muted-foreground">Token</dt>
                    <dd class="font-mono">…{{ state.credentialHint }}</dd>
                </template>
            </dl>
            <p v-if="state.lastError && state.status !== 'a_reconnecter'" class="text-muted-foreground">
                Dernière erreur : {{ state.lastError }}
            </p>
        </div>

        <template v-if="connected">
            <div v-if="!replacing && confirming === null" class="flex flex-wrap items-center gap-3">
                <Button
                    type="button"
                    variant="outline"
                    :disabled="form.processing || state?.status === 'a_reconnecter'"
                    @click="form.post(url('cloudflare-sync'), { preserveScroll: true })"
                >
                    Synchroniser maintenant
                </Button>
                <Button type="button" variant="outline" @click="replacing = true">Remplacer le token</Button>
                <Button type="button" variant="destructive" @click="confirming = 'disconnect'">Déconnecter</Button>
            </div>
        </template>

        <div v-if="confirming === 'disconnect'" class="space-y-3">
            <p class="text-sm text-muted-foreground">
                Le token sera effacé de Pulsamet et la synchronisation s'arrêtera. Les données déjà importées sont
                conservées. Pulsamet ne révoque pas le token chez Cloudflare : pensez à le faire depuis votre tableau de
                bord Cloudflare.
            </p>
            <div class="flex flex-wrap items-center gap-3">
                <Button
                    type="button"
                    variant="destructive"
                    :disabled="form.processing"
                    @click="remove('cloudflare-connection')"
                >
                    Confirmer la déconnexion
                </Button>
                <Button type="button" variant="ghost" @click="confirming = null">Annuler</Button>
            </div>
        </div>

        <div v-if="confirming === 'history'" class="space-y-3">
            <p class="text-sm text-muted-foreground">
                Toutes les statistiques Cloudflare importées pour ce site seront supprimées. Si la connexion est active,
                l'import repart des dernières 24 heures puis rattrape l'historique.
            </p>
            <div class="flex flex-wrap items-center gap-3">
                <Button
                    type="button"
                    variant="destructive"
                    :disabled="form.processing"
                    @click="remove('cloudflare-history')"
                >
                    Confirmer la suppression
                </Button>
                <Button type="button" variant="ghost" @click="confirming = null">Annuler</Button>
            </div>
        </div>

        <form
            v-if="!connected || replacing"
            class="space-y-5"
            autocomplete="off"
            @submit.prevent="submit(connected ? 'put' : 'post')"
        >
            <details v-if="!connected" class="rounded-md border p-4 text-sm">
                <summary class="cursor-pointer font-medium">Créer le token Cloudflare</summary>
                <ol class="mt-3 list-decimal space-y-1.5 pl-5 text-muted-foreground">
                    <li>
                        Ouvrez
                        <a
                            href="https://dash.cloudflare.com/profile/api-tokens"
                            target="_blank"
                            rel="noopener noreferrer"
                            class="text-foreground underline underline-offset-4"
                        >
                            dash.cloudflare.com/profile/api-tokens
                        </a>
                        et cliquez sur « Créer un jeton » (Create Token).
                    </li>
                    <li>
                        Dans « Politiques », choisissez « Commencer de zéro », puis « Commencer avec une politique de
                        zone ».
                    </li>
                    <li>Remplacez « Toutes les zones » par « Zone spécifique » et choisissez la zone de ce site.</li>
                    <li>
                        Cochez « Lu » (Read) sur les permissions « Zone » et « Analytique » (Analytics). Rien d'autre :
                        Pulsamet n'a besoin que de la lecture.
                    </li>
                    <li>
                        Cliquez sur « Continuer vers le résumé », puis « Créer un jeton ». Copiez le token et collez-le
                        ci-dessous. N'utilisez jamais la Global API Key.
                    </li>
                </ol>
            </details>

            <Field :data-invalid="form.errors.token ? true : undefined">
                <FieldLabel for="cloudflare-token">Token Cloudflare</FieldLabel>
                <Input
                    id="cloudflare-token"
                    v-model="form.token"
                    type="password"
                    autocomplete="off"
                    :aria-invalid="form.errors.token ? true : undefined"
                    required
                />
                <FieldDescription
                    >Votre token reste chiffré et n'est jamais affiché après enregistrement.</FieldDescription
                >
                <FieldError v-if="form.errors.token">{{ form.errors.token }}</FieldError>
            </Field>

            <Field :data-invalid="form.errors.zone_id ? true : undefined">
                <FieldLabel for="cloudflare-zone">Zone ID (facultatif)</FieldLabel>
                <Input
                    id="cloudflare-zone"
                    v-model="form.zone_id"
                    class="font-mono"
                    autocomplete="off"
                    :aria-invalid="form.errors.zone_id ? true : undefined"
                />
                <FieldDescription>
                    La zone est retrouvée depuis le domaine du site. Indiquez son identifiant seulement si elle est
                    introuvable.
                </FieldDescription>
                <FieldError v-if="form.errors.zone_id">{{ form.errors.zone_id }}</FieldError>
            </Field>

            <Field :data-invalid="form.errors.excluded_hosts ? true : undefined">
                <FieldLabel for="cloudflare-excluded">Hostnames à exclure (facultatif)</FieldLabel>
                <Textarea
                    id="cloudflare-excluded"
                    v-model="form.excluded_hosts"
                    :rows="3"
                    class="font-mono"
                    :aria-invalid="form.errors.excluded_hosts ? true : undefined"
                />
                <FieldDescription>
                    Un hostname par ligne, par exemple un sous-domaine qui a son propre site dans Pulsamet.
                </FieldDescription>
                <FieldError v-if="form.errors.excluded_hosts">{{ form.errors.excluded_hosts }}</FieldError>
            </Field>

            <div class="flex flex-wrap items-center gap-3">
                <Button type="button" variant="outline" :disabled="form.processing || !form.token" @click="test">
                    Tester la connexion
                </Button>
                <Button type="submit" :disabled="form.processing || !form.token">
                    {{ connected ? 'Remplacer le token' : 'Connecter' }}
                </Button>
                <Button v-if="replacing" type="button" variant="ghost" @click="replacing = false">Annuler</Button>
            </div>
        </form>

        <div v-if="check" class="space-y-3 rounded-md border p-4 text-sm" role="status">
            <p class="font-medium">
                Zone trouvée : <span class="font-mono">{{ check.zone.name }}</span>
                <span v-if="check.zone.plan" class="font-normal text-muted-foreground"> ({{ check.zone.plan }})</span>
            </p>
            <p>
                <span class="text-muted-foreground">Hostnames importés : </span>
                <span class="font-mono break-words">{{ check.coveredHosts.join(', ') }}</span>
            </p>
            <p v-if="check.ignoredHosts.length" class="text-muted-foreground">
                Ignorés, hors de la zone : <span class="font-mono">{{ check.ignoredHosts.join(', ') }}</span>
            </p>
            <p v-if="check.overlappingHosts.length" class="text-muted-foreground">
                Ce filtre importe aussi le trafic de
                <span class="font-mono">{{ check.overlappingHosts.join(', ') }}</span>, qui
                {{ check.overlappingHosts.length > 1 ? 'ont' : 'a' }}
                son propre site : excluez-le ci-dessus pour ne pas le compter deux fois.
            </p>
            <ul class="space-y-1">
                <li v-for="metric in check.metrics" :key="metric.metric" class="flex flex-wrap gap-x-2">
                    <span class="w-48">{{ metricLabels[metric.metric] }}</span>
                    <span class="text-muted-foreground">{{ availabilityLabels[metric.availability] }}</span>
                </li>
            </ul>
            <p v-if="check.historyDays" class="text-muted-foreground">
                Historique que Cloudflare permet de rattraper : {{ check.historyDays }} jours.
            </p>
        </div>

        <div v-if="state && confirming === null && !replacing" class="border-t pt-4">
            <Button type="button" variant="ghost" class="text-destructive" @click="confirming = 'history'">
                Supprimer les données importées
            </Button>
        </div>
    </div>
</template>
