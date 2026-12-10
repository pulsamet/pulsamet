<script setup lang="ts">
import MonitorForm from '@/components/MonitorForm.vue';
import AppLayout from '@/layouts/AppLayout.vue';
import { usePage } from '@inertiajs/vue3';
import type { MonitorFormOptions, MonitorFormValues } from '@/types/monitoring';

defineOptions({ layout: AppLayout });

const props = defineProps<{ monitor: MonitorFormValues; options: MonitorFormOptions }>();

const requestedSite = props.options.sites.find(
    (site) => String(site.id) === new URLSearchParams(usePage().url.split('?')[1] ?? '').get('site'),
);
const prefilled: MonitorFormValues =
    requestedSite === undefined
        ? props.monitor
        : { ...props.monitor, site_id: requestedSite.id, url: `https://${requestedSite.domain}/` };
</script>

<template>
    <header>
        <h1 class="text-xl font-semibold tracking-tight">Créer un moniteur</h1>
        <p class="text-sm text-muted-foreground">Les vérifications démarrent dès l'enregistrement.</p>
    </header>

    <div class="pt-2">
        <MonitorForm
            :monitor="prefilled"
            :options="options"
            action="/monitors"
            method="post"
            submit-label="Créer le moniteur"
            cancel-href="/monitors"
        />
    </div>
</template>
