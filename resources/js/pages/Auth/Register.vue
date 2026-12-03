<script setup lang="ts">
import FormField from '@/components/FormField.vue';
import { Button } from '@/components/ui/button';
import GuestLayout from '@/layouts/GuestLayout.vue';
import { Form, Link } from '@inertiajs/vue3';

defineOptions({ layout: GuestLayout });
</script>

<template>
    <header class="space-y-1.5">
        <h1 class="text-2xl font-semibold tracking-tight">Créer un compte</h1>
        <p class="text-sm text-muted-foreground">Renseignez vos informations pour commencer.</p>
    </header>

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
        <Button type="submit" size="lg" class="w-full" :disabled="processing">Créer le compte</Button>
    </Form>

    <p class="text-center text-sm text-muted-foreground">
        Déjà un compte ?
        <Link href="/login" class="font-medium text-foreground underline-offset-4 hover:underline">Se connecter</Link>
    </p>
</template>
