<script setup lang="ts">
import MonitorForm from '@/components/MonitorForm.vue';
import AppLayout from '@/layouts/AppLayout.vue';
import type { MonitorFormOptions, MonitorFormValues } from '@/types/monitoring';

defineOptions({ layout: AppLayout });

defineProps<{ monitor: MonitorFormValues; options: MonitorFormOptions }>();
</script>

<template>
    <header>
        <h1 class="text-xl font-semibold tracking-tight">Créer un moniteur</h1>
        <p class="text-sm text-muted-foreground">Les vérifications démarrent dès l'enregistrement.</p>
    </header>

    <div class="pt-2">
        <MonitorForm
            :monitor="monitor"
            :options="options"
            action="/monitors"
            method="post"
            submit-label="Créer le moniteur"
            cancel-href="/monitors"
        />
    </div>
</template>
