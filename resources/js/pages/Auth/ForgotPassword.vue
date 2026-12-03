<script setup lang="ts">
import FormField from '@/components/FormField.vue';
import { Button } from '@/components/ui/button';
import GuestLayout from '@/layouts/GuestLayout.vue';
import { Form, Link } from '@inertiajs/vue3';

defineOptions({ layout: GuestLayout });
</script>

<template>
    <header class="space-y-1.5">
        <h1 class="text-2xl font-semibold tracking-tight">Mot de passe oublié</h1>
        <p class="text-sm text-muted-foreground">
            Saisissez votre adresse e-mail pour recevoir un lien de réinitialisation.
        </p>
    </header>

    <Form action="/forgot-password" method="post" class="space-y-5" #default="{ errors, processing }">
        <FormField
            label="Adresse e-mail"
            name="email"
            type="email"
            autocomplete="email"
            :error="errors.email"
            required
        />
        <Button type="submit" size="lg" class="w-full" :disabled="processing">Envoyer le lien</Button>
    </Form>

    <p class="text-center text-sm text-muted-foreground">
        <Link href="/login" class="font-medium text-foreground underline-offset-4 hover:underline"
            >Retour à la connexion</Link
        >
    </p>
</template>
