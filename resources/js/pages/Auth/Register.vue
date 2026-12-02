<script setup lang="ts">
import { Form, Link } from '@inertiajs/vue3';
import AppButton from '../../components/AppButton.vue';
import FormField from '../../components/FormField.vue';
import GuestLayout from '../../layouts/GuestLayout.vue';

defineOptions({ layout: GuestLayout });
</script>

<template>
    <h1 class="mb-6 text-xl font-semibold">Créer un compte</h1>

    <Form action="/register" method="post" class="space-y-5" #default="{ errors, processing }">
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
        <AppButton type="submit" class="w-full" :loading="processing">Créer le compte</AppButton>
    </Form>

    <p class="mt-6 text-center text-sm text-muted">
        <Link href="/login" class="hover:text-foreground">Déjà un compte ? Se connecter</Link>
    </p>
</template>
