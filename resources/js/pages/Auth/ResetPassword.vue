<script setup lang="ts">
import FormField from '@/components/FormField.vue';
import { Button } from '@/components/ui/button';
import GuestLayout from '@/layouts/GuestLayout.vue';
import { Form } from '@inertiajs/vue3';

defineOptions({ layout: GuestLayout });

defineProps<{ token: string; email: string }>();
</script>

<template>
    <header class="space-y-1.5">
        <h1 class="text-2xl font-semibold tracking-tight">Nouveau mot de passe</h1>
        <p class="text-sm text-muted-foreground">Choisissez un nouveau mot de passe pour votre compte.</p>
    </header>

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
        <Button type="submit" size="lg" class="w-full" :disabled="processing">Réinitialiser le mot de passe</Button>
    </Form>
</template>
