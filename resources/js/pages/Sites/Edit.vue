<script setup lang="ts">
import CodeBlock from '@/components/CodeBlock.vue';
import IntegrationExamples from '@/components/IntegrationExamples.vue';
import SettingsSection from '@/components/SettingsSection.vue';
import SiteFields from '@/components/SiteFields.vue';
import { Button } from '@/components/ui/button';
import AppLayout from '@/layouts/AppLayout.vue';
import type { SiteFormValues } from '@/types';
import { Form } from '@inertiajs/vue3';
import { ref } from 'vue';

defineOptions({ layout: AppLayout });

const props = defineProps<{
    site: SiteFormValues & { id: number; publicId: string; lastEventAt: string | null };
    snippet: string;
}>();

const confirmingDeletion = ref(false);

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
        <SettingsSection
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
