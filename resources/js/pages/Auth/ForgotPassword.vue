<script setup lang="ts">
import FormField from '@/components/FormField.vue';
import { Button } from '@/components/ui/button';
import GuestLayout from '@/layouts/GuestLayout.vue';
import { Form, Link } from '@inertiajs/vue3';

defineOptions({ layout: GuestLayout });
</script>

<template>
    <div class="mb-6 space-y-1">
        <h1 class="text-xl font-semibold">Mot de passe oublié</h1>
        <p class="text-sm text-muted-foreground">
            Saisissez votre adresse e-mail pour recevoir un lien de réinitialisation.
        </p>
    </div>

    <Form action="/forgot-password" method="post" class="space-y-5" #default="{ errors, processing }">
        <FormField
            label="Adresse e-mail"
            name="email"
            type="email"
            autocomplete="email"
            :error="errors.email"
            required
        />
        <Button type="submit" class="w-full" :disabled="processing">Envoyer le lien</Button>
    </Form>

    <p class="mt-6 text-center text-sm text-muted-foreground">
        <Link href="/login" class="hover:text-foreground">Retour à la connexion</Link>
    </p>
</template>
