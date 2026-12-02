<script setup lang="ts">
import { Form } from '@inertiajs/vue3';
import { ref } from 'vue';
import AppButton from '../../components/AppButton.vue';
import AppCard from '../../components/AppCard.vue';
import SiteFields from '../../components/SiteFields.vue';
import AppLayout from '../../layouts/AppLayout.vue';
import type { SiteFormValues } from '../../types';

defineOptions({ layout: AppLayout });

const props = defineProps<{
    site: SiteFormValues & { id: number; publicId: string; lastEventAt: string | null };
    snippet: string;
}>();

const copied = ref(false);
const confirmingDeletion = ref(false);

async function copySnippet() {
    await navigator.clipboard.writeText(props.snippet);
    copied.value = true;
    setTimeout(() => (copied.value = false), 2000);
}

function formatLastEvent(value: string | null) {
    if (value === null) {
        return 'Aucun événement reçu';
    }

    return new Date(value).toLocaleString('fr-FR', {
        dateStyle: 'medium',
        timeStyle: 'medium',
        timeZone: props.site.timezone,
    });
}
</script>

<template>
    <div class="mb-6">
        <h1 class="text-2xl font-semibold">{{ site.name }}</h1>
        <p class="text-sm text-muted">{{ site.domain }}</p>
    </div>

    <div class="space-y-6">
        <AppCard title="Installation">
            <p class="mb-3 text-sm text-muted">
                Collez ce script dans la balise &lt;head&gt; de chaque page de votre site.
            </p>
            <pre
                class="overflow-x-auto rounded-lg border border-border bg-background p-4 font-mono text-xs"
            ><code>{{ snippet }}</code></pre>
            <div class="mt-3 flex items-center justify-between gap-4">
                <AppButton variant="secondary" @click="copySnippet">{{ copied ? 'Copié' : 'Copier' }}</AppButton>
                <p class="text-sm" :class="site.lastEventAt ? 'text-success' : 'text-muted'" role="status">
                    {{ formatLastEvent(site.lastEventAt) }}
                </p>
            </div>
        </AppCard>

        <AppCard title="Paramètres">
            <Form :action="`/sites/${site.id}`" method="put" class="space-y-6" #default="{ errors, processing }">
                <SiteFields :site="site" :errors="errors" />
                <AppButton type="submit" :loading="processing">Enregistrer</AppButton>
            </Form>
        </AppCard>

        <AppCard title="Zone dangereuse">
            <p class="mb-4 text-sm text-muted">
                La suppression du site est définitive et son script cessera de collecter des données.
            </p>
            <AppButton v-if="!confirmingDeletion" variant="danger" @click="confirmingDeletion = true">
                Supprimer le site
            </AppButton>
            <Form
                v-else
                :action="`/sites/${site.id}`"
                method="delete"
                class="flex items-center gap-3"
                #default="{ processing }"
            >
                <AppButton type="submit" variant="danger" :loading="processing">Confirmer la suppression</AppButton>
                <AppButton variant="secondary" @click="confirmingDeletion = false">Annuler</AppButton>
            </Form>
        </AppCard>
    </div>
</template>
