<script setup lang="ts">
import FormField from '@/components/FormField.vue';
import { Button } from '@/components/ui/button';
import { Label } from '@/components/ui/label';
import GuestLayout from '@/layouts/GuestLayout.vue';
import { Form, Link } from '@inertiajs/vue3';

defineOptions({ layout: GuestLayout });

defineProps<{ canRegister: boolean }>();
</script>

<template>
    <div class="mb-6 space-y-1">
        <h1 class="text-xl font-semibold">Connexion</h1>
        <p class="text-sm text-muted-foreground">Connectez-vous pour accéder à vos statistiques.</p>
    </div>

    <Form
        action="/login"
        method="post"
        class="space-y-5"
        :reset-on-success="['password']"
        #default="{ errors, processing }"
    >
        <FormField
            label="Adresse e-mail"
            name="email"
            type="email"
            autocomplete="username"
            :error="errors.email"
            required
        />
        <FormField
            label="Mot de passe"
            name="password"
            type="password"
            autocomplete="current-password"
            :error="errors.password"
            required
        />
        <Label class="font-normal text-muted-foreground">
            <input type="checkbox" name="remember" value="true" class="size-4 rounded border-input accent-primary" />
            Rester connecté
        </Label>
        <Button type="submit" class="w-full" :disabled="processing">Se connecter</Button>
    </Form>

    <p class="mt-6 text-center text-sm text-muted-foreground">
        <Link href="/forgot-password" class="hover:text-foreground">Mot de passe oublié ?</Link>
        <template v-if="canRegister">
            <span class="mx-2" aria-hidden="true">·</span>
            <Link href="/register" class="hover:text-foreground">Créer un compte</Link>
        </template>
    </p>
</template>
