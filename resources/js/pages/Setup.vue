<script setup lang="ts">
import { Form } from '@inertiajs/vue3';
import AppButton from '../components/AppButton.vue';
import FormField from '../components/FormField.vue';
import GuestLayout from '../layouts/GuestLayout.vue';

defineOptions({ layout: GuestLayout });
</script>

<template>
    <h1 class="text-xl font-semibold">Bienvenue sur Pulsamet</h1>
    <p class="mt-1 mb-6 text-sm text-muted">Créez le compte administrateur pour terminer l'installation.</p>

    <Form action="/setup" method="post" class="space-y-5" #default="{ errors, processing }">
        <FormField label="Nom" name="name" autocomplete="name" :error="errors.name" required />
        <FormField
            label="Adresse e-mail"
            name="email"
            type="email"
            autocomplete="email"
            :error="errors.email"
            required
        />
        <FormField
            label="Mot de passe"
            name="password"
            type="password"
            autocomplete="new-password"
            hint="12 caractères minimum."
            :error="errors.password"
            required
        />
        <FormField
            label="Confirmation du mot de passe"
            name="password_confirmation"
            type="password"
            autocomplete="new-password"
            :error="errors.password_confirmation"
            required
        />
        <AppButton type="submit" class="w-full" :loading="processing">Créer l'administrateur</AppButton>
    </Form>
</template>
