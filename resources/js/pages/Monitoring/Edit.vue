<script setup lang="ts">
import MonitorForm from '@/components/MonitorForm.vue';
import AppLayout from '@/layouts/AppLayout.vue';
import type { MonitorFormOptions, MonitorFormValues } from '@/types/monitoring';

defineOptions({ layout: AppLayout });

defineProps<{ monitor: MonitorFormValues & { id: number }; options: MonitorFormOptions }>();
</script>

<template>
    <header>
        <h1 class="text-xl font-semibold tracking-tight">Modifier le moniteur</h1>
        <p class="text-sm text-muted-foreground">{{ monitor.name }}</p>
    </header>

    <div class="pt-2">
        <MonitorForm
            :monitor="monitor"
            :options="options"
            :action="`/monitors/${monitor.id}`"
            method="put"
            submit-label="Enregistrer"
            :cancel-href="`/monitors/${monitor.id}`"
        />
    </div>
</template>
