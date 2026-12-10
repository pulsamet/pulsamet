<script setup lang="ts">
import CloudflareSettings from '@/components/CloudflareSettings.vue';
import CodeBlock from '@/components/CodeBlock.vue';
import IntegrationExamples from '@/components/IntegrationExamples.vue';
import SiteChecklistPanel from '@/components/SiteChecklist.vue';
import SettingsSection from '@/components/SettingsSection.vue';
import SiteFields from '@/components/SiteFields.vue';
import { Alert, AlertDescription } from '@/components/ui/alert';
import { Button } from '@/components/ui/button';
import AppLayout from '@/layouts/AppLayout.vue';
import type { CloudflareCheck, CloudflareState, ServerKey, SiteChecklist, SiteFormValues } from '@/types';
import { Form } from '@inertiajs/vue3';
import { TriangleAlert } from '@lucide/vue';
import { computed, ref } from 'vue';

defineOptions({ layout: AppLayout });

const props = defineProps<{
    site: SiteFormValues & { id: number; publicId: string; lastEventAt: string | null };
    snippet: string;
    serverKey: ServerKey | null;
    newServerKey: string | null;
    cloudflare: CloudflareState | null;
    cloudflareCheck: CloudflareCheck | null;
    eventsEndpoint: string;
    checklist: SiteChecklist;
}>();

const confirmingDeletion = ref(false);
const confirmingKeyAction = ref<'regenerate' | 'revoke' | null>(null);

const serverExample = computed(
    () => `Http::withToken(config('services.pulsamet.key'))
    ->post('${props.eventsEndpoint}', [
        'name' => 'inscription',
        'url' => $request->fullUrl(),
        'ip' => $request->ip(),
        'user_agent' => $request->userAgent(),
        'props' => ['offre' => 'premium'],
    ]);`,
);

function formatLastEvent(value: string | null) {
    if (value === null) {
        return 'En attente du premier événement';
    }

    const date = new Date(value).toLocaleString('fr-FR', {
        dateStyle: 'medium',
        timeStyle: 'short',
        timeZone: props.site.timezone,
    });

    return `Dernier événement reçu le ${date}`;
}
</script>

<template>
    <header>
        <h1 class="text-xl font-semibold tracking-tight">Paramètres</h1>
        <p class="text-sm text-muted-foreground">Installation et configuration de {{ site.domain }}.</p>
    </header>

    <div class="space-y-8 pt-2">
        <SiteChecklistPanel :checklist="checklist" />

        <SettingsSection
            id="installation"
            title="Installation"
            description="Collez ce script dans la balise <head> de chaque page de votre site."
        >
            <div class="space-y-3">
                <CodeBlock :code="snippet" />
                <p class="flex items-center gap-2 text-sm text-muted-foreground" role="status">
                    <span
                        :class="['size-2 rounded-full', site.lastEventAt ? 'bg-success' : 'bg-chart-3']"
                        aria-hidden="true"
                    />
                    {{ formatLastEvent(site.lastEventAt) }}
                </p>
            </div>
        </SettingsSection>

        <SettingsSection
            title="Exemples d'intégration"
            description="Suivre des événements, respecter le consentement ou exclure vos propres visites."
        >
            <IntegrationExamples :snippet="snippet" :engagement-events="site.engagementEvents" />
        </SettingsSection>

        <SettingsSection
            title="API serveur"
            description="Envoyez des événements depuis votre serveur (inscription, paiement…) : ils ne dépendent pas du navigateur et ne sont pas bloqués par les bloqueurs de publicité."
        >
            <div class="space-y-4">
                <Alert v-if="newServerKey" class="border-chart-3/40">
                    <TriangleAlert />
                    <AlertDescription class="space-y-3">
                        <p class="font-medium text-foreground">Copiez-la maintenant : elle ne sera plus affichée.</p>
                        <CodeBlock :code="newServerKey" />
                    </AlertDescription>
                </Alert>

                <Form
                    v-if="!serverKey"
                    :action="`/sites/${site.id}/server-key`"
                    method="post"
                    #default="{ processing }"
                >
                    <Button type="submit" :disabled="processing">Générer une clé</Button>
                </Form>

                <template v-else>
                    <p class="font-mono text-sm">{{ serverKey.hint }}…</p>

                    <div v-if="confirmingKeyAction === null" class="flex flex-wrap items-center gap-3">
                        <Button type="button" variant="outline" @click="confirmingKeyAction = 'regenerate'">
                            Régénérer
                        </Button>
                        <Button type="button" variant="destructive" @click="confirmingKeyAction = 'revoke'">
                            Révoquer
                        </Button>
                    </div>
                    <Form
                        v-else
                        :action="`/sites/${site.id}/server-key`"
                        :method="confirmingKeyAction === 'revoke' ? 'delete' : 'post'"
                        class="space-y-3"
                        #default="{ processing }"
                        @success="confirmingKeyAction = null"
                    >
                        <p class="text-sm text-muted-foreground">
                            {{
                                confirmingKeyAction === 'revoke'
                                    ? 'La clé sera révoquée et cessera de fonctionner immédiatement.'
                                    : "L'ancienne clé cessera de fonctionner immédiatement."
                            }}
                        </p>
                        <div class="flex flex-wrap items-center gap-3">
                            <Button
                                type="submit"
                                :variant="confirmingKeyAction === 'revoke' ? 'destructive' : 'default'"
                                :disabled="processing"
                            >
                                {{
                                    confirmingKeyAction === 'revoke'
                                        ? 'Confirmer la révocation'
                                        : 'Confirmer la régénération'
                                }}
                            </Button>
                            <Button type="button" variant="ghost" @click="confirmingKeyAction = null">Annuler</Button>
                        </div>
                    </Form>
                </template>

                <div class="space-y-2">
                    <p class="text-sm text-muted-foreground">Exemple avec Laravel (PHP) :</p>
                    <CodeBlock :code="serverExample" />
                </div>
            </div>
        </SettingsSection>

        <SettingsSection
            id="cloudflare"
            title="Cloudflare"
            description="Statistiques réseau, cache et sécurité de votre zone, en lecture seule."
        >
            <CloudflareSettings
                :site-id="site.id"
                :timezone="site.timezone"
                :state="cloudflare"
                :check="cloudflareCheck"
            />
        </SettingsSection>

        <SettingsSection title="Général" description="Domaines acceptés, fuseau horaire et règles de collecte.">
            <Form :action="`/sites/${site.id}`" method="put" class="space-y-6" #default="{ errors, processing }">
                <SiteFields :site="site" :errors="errors" />
                <Button type="submit" :disabled="processing">Enregistrer</Button>
            </Form>
        </SettingsSection>

        <SettingsSection
            title="Supprimer le site"
            description="La suppression est définitive et le script cessera de collecter des données."
            tone="danger"
        >
            <Button v-if="!confirmingDeletion" variant="destructive" @click="confirmingDeletion = true">
                Supprimer le site
            </Button>
            <Form
                v-else
                :action="`/sites/${site.id}`"
                method="delete"
                class="flex flex-wrap items-center gap-3"
                #default="{ processing }"
            >
                <Button type="submit" variant="destructive" :disabled="processing">Confirmer la suppression</Button>
                <Button type="button" variant="ghost" @click="confirmingDeletion = false">Annuler</Button>
            </Form>
        </SettingsSection>
    </div>
</template>
