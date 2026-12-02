<script setup lang="ts">
import { Form, Link } from '@inertiajs/vue3';
import AppButton from '../../components/AppButton.vue';
import FormField from '../../components/FormField.vue';
import GuestLayout from '../../layouts/GuestLayout.vue';

defineOptions({ layout: GuestLayout });
</script>

<template>
    <h1 class="text-xl font-semibold">Mot de passe oublié</h1>
    <p class="mt-1 mb-6 text-sm text-muted">
        Saisissez votre adresse e-mail pour recevoir un lien de réinitialisation.
    </p>

    <Form action="/forgot-password" method="post" class="space-y-5" #default="{ errors, processing }">
        <FormField
            label="Adresse e-mail"
            name="email"
            type="email"
            autocomplete="email"
            :error="errors.email"
            required
        />
        <AppButton type="submit" class="w-full" :loading="processing">Envoyer le lien</AppButton>
    </Form>

    <p class="mt-6 text-center text-sm text-muted">
        <Link href="/login" class="hover:text-foreground">Retour à la connexion</Link>
    </p>
</template>
