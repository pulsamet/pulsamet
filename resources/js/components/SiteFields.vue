<script setup lang="ts">
import FormField from '@/components/FormField.vue';
import TimezoneField from '@/components/TimezoneField.vue';
import type { SiteFormValues } from '@/types';
import { computed } from 'vue';

const props = defineProps<{ site: SiteFormValues; errors: Partial<Record<string, string>> }>();

const timezones = computed(() => {
    const names = Intl.supportedValuesOf('timeZone');

    return names.includes(props.site.timezone) ? ['UTC', ...names.filter((n) => n !== 'UTC')] : ['UTC', ...names];
});
</script>

<template>
    <div class="space-y-5">
        <FormField label="Nom du site" name="name" :default-value="site.name" :error="errors.name" required />
        <FormField
            label="Domaine principal"
            name="domain"
            :default-value="site.domain"
            :error="errors.domain"
            hint="Nom d'hôte sans schéma ni chemin, par exemple exemple.com."
            required
        />
        <FormField
            label="Domaines additionnels"
            name="additional_domains"
            type="textarea"
            :default-value="site.additionalDomains"
            :error="errors.additional_domains"
            hint="Un domaine par ligne. Le joker *.exemple.com est autorisé."
        />
        <TimezoneField
            label="Fuseau horaire"
            name="timezone"
            :options="timezones"
            :default-value="site.timezone || 'UTC'"
            :error="errors.timezone"
        />
        <FormField
            label="Chemins exclus"
            name="excluded_paths"
            type="textarea"
            :default-value="site.excludedPaths"
            :error="errors.excluded_paths"
            hint="Un motif par ligne, par exemple /admin/*."
        />
        <FormField
            label="Événements d'engagement"
            name="engagement_events"
            type="textarea"
            :default-value="site.engagementEvents"
            :error="errors.engagement_events"
            hint="Un nom d'événement par ligne."
        />
    </div>
</template>
