<script setup lang="ts">
import FormField from '@/components/FormField.vue';
import { Button } from '@/components/ui/button';
import GuestLayout from '@/layouts/GuestLayout.vue';
import { Form } from '@inertiajs/vue3';

defineOptions({ layout: GuestLayout });
</script>

<template>
    <div class="mb-6 space-y-1">
        <h1 class="text-xl font-semibold">Bienvenue sur Pulsamet</h1>
        <p class="text-sm text-muted-foreground">Créez le compte administrateur pour terminer l'installation.</p>
    </div>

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
        <Button type="submit" class="w-full" :disabled="processing">Créer l'administrateur</Button>
    </Form>
</template>
