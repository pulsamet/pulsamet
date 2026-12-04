<script setup lang="ts">
import FormField from '@/components/FormField.vue';
import { Button } from '@/components/ui/button';
import GuestLayout from '@/layouts/GuestLayout.vue';
import { Form, usePage } from '@inertiajs/vue3';

defineOptions({ layout: GuestLayout });

defineProps<{ name: string; email: string }>();

const page = usePage();
</script>

<template>
    <header class="space-y-1.5">
        <h1 class="text-2xl font-semibold tracking-tight">Bienvenue, {{ name }}</h1>
        <p class="text-sm text-muted-foreground">Choisissez un mot de passe pour activer votre compte.</p>
    </header>

    <Form :action="page.url" method="put" class="space-y-5" #default="{ errors, processing }">
        <FormField
            label="Adresse e-mail"
            name="email"
            type="email"
            autocomplete="username"
            :default-value="email"
            readonly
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
        <Button type="submit" size="lg" class="w-full" :disabled="processing">Activer mon compte</Button>
    </Form>
</template>
