<script setup lang="ts">
import { Form } from '@inertiajs/vue3';
import AppButton from '../../components/AppButton.vue';
import FormField from '../../components/FormField.vue';
import GuestLayout from '../../layouts/GuestLayout.vue';

defineOptions({ layout: GuestLayout });

defineProps<{ token: string; email: string }>();
</script>

<template>
    <h1 class="mb-6 text-xl font-semibold">Nouveau mot de passe</h1>

    <Form action="/reset-password" method="post" class="space-y-5" #default="{ errors, processing }">
        <input type="hidden" name="token" :value="token" />
        <FormField
            label="Adresse e-mail"
            name="email"
            type="email"
            autocomplete="username"
            :default-value="email"
            :error="errors.email"
            readonly
        />
        <FormField
            label="Nouveau mot de passe"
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
        <AppButton type="submit" class="w-full" :loading="processing">Réinitialiser le mot de passe</AppButton>
    </Form>
</template>
