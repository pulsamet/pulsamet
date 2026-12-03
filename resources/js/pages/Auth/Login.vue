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
    <header class="space-y-1.5">
        <h1 class="text-2xl font-semibold tracking-tight">Connexion</h1>
        <p class="text-sm text-muted-foreground">Connectez-vous pour accéder à vos statistiques.</p>
    </header>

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
        <div class="flex items-center justify-between gap-4">
            <Label class="font-normal text-muted-foreground">
                <input type="checkbox" name="remember" value="true" class="size-4 accent-primary" />
                Rester connecté
            </Label>
            <Link
                href="/forgot-password"
                class="text-sm text-muted-foreground underline-offset-4 hover:text-foreground hover:underline"
            >
                Mot de passe oublié ?
            </Link>
        </div>
        <Button type="submit" size="lg" class="w-full" :disabled="processing">Se connecter</Button>
    </Form>

    <p v-if="canRegister" class="text-center text-sm text-muted-foreground">
        Pas encore de compte ?
        <Link href="/register" class="font-medium text-foreground underline-offset-4 hover:underline"
            >Créer un compte</Link
        >
    </p>
</template>
