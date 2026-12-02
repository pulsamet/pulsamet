<script setup lang="ts">
import { Form } from '@inertiajs/vue3';
import AppButton from '../../components/AppButton.vue';
import AppCard from '../../components/AppCard.vue';
import SiteFields from '../../components/SiteFields.vue';
import AppLayout from '../../layouts/AppLayout.vue';
import type { SiteFormValues } from '../../types';

defineOptions({ layout: AppLayout });

defineProps<{ site: SiteFormValues }>();
</script>

<template>
    <h1 class="mb-6 text-2xl font-semibold">Ajouter un site</h1>

    <AppCard>
        <Form action="/sites" method="post" class="space-y-6" #default="{ errors, processing }">
            <SiteFields :site="site" :errors="errors" />
            <div class="flex gap-3">
                <AppButton type="submit" :loading="processing">Créer le site</AppButton>
                <AppButton variant="secondary" href="/sites">Annuler</AppButton>
            </div>
        </Form>
    </AppCard>
</template>
