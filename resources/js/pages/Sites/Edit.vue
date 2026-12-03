<script setup lang="ts">
import CodeBlock from '@/components/CodeBlock.vue';
import IntegrationExamples from '@/components/IntegrationExamples.vue';
import SiteFields from '@/components/SiteFields.vue';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';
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
    <div>
        <h1 class="text-2xl font-semibold">{{ site.name }}</h1>
        <p class="text-sm text-muted-foreground">{{ site.domain }}</p>
    </div>

    <Card>
        <CardHeader>
            <CardTitle>Installation</CardTitle>
            <CardDescription
                >Collez ce script dans la balise &lt;head&gt; de chaque page de votre site.</CardDescription
            >
        </CardHeader>
        <CardContent class="space-y-3">
            <CodeBlock :code="snippet" />
            <p class="text-sm" :class="site.lastEventAt ? 'text-success' : 'text-muted-foreground'" role="status">
                {{ formatLastEvent(site.lastEventAt) }}
            </p>
        </CardContent>
    </Card>

    <Card>
        <CardHeader>
            <CardTitle>Exemples d'intégration</CardTitle>
        </CardHeader>
        <CardContent>
            <IntegrationExamples :snippet="snippet" :engagement-events="site.engagementEvents" />
        </CardContent>
    </Card>

    <Card>
        <CardHeader>
            <CardTitle>Paramètres</CardTitle>
        </CardHeader>
        <CardContent>
            <Form :action="`/sites/${site.id}`" method="put" class="space-y-6" #default="{ errors, processing }">
                <SiteFields :site="site" :errors="errors" />
                <Button type="submit" :disabled="processing">Enregistrer</Button>
            </Form>
        </CardContent>
    </Card>

    <Card class="border-destructive/40">
        <CardHeader>
            <CardTitle class="text-destructive">Zone dangereuse</CardTitle>
            <CardDescription>
                La suppression du site est définitive et son script cessera de collecter des données.
            </CardDescription>
        </CardHeader>
        <CardContent>
            <Button v-if="!confirmingDeletion" variant="destructive" @click="confirmingDeletion = true">
                Supprimer le site
            </Button>
            <Form
                v-else
                :action="`/sites/${site.id}`"
                method="delete"
                class="flex items-center gap-3"
                #default="{ processing }"
            >
                <Button type="submit" variant="destructive" :disabled="processing">Confirmer la suppression</Button>
                <Button type="button" variant="secondary" @click="confirmingDeletion = false">Annuler</Button>
            </Form>
        </CardContent>
    </Card>
</template>
