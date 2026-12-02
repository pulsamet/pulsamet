<script setup lang="ts">
import { Form, Link } from '@inertiajs/vue3';
import AppButton from '../../components/AppButton.vue';
import FormField from '../../components/FormField.vue';
import GuestLayout from '../../layouts/GuestLayout.vue';

defineOptions({ layout: GuestLayout });

defineProps<{ canRegister: boolean }>();
</script>

<template>
    <h1 class="mb-6 text-xl font-semibold">Connexion</h1>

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
        <label class="flex items-center gap-2 text-sm text-muted">
            <input type="checkbox" name="remember" value="true" class="size-4 rounded border-border accent-accent" />
            Rester connecté
        </label>
        <AppButton type="submit" class="w-full" :loading="processing">Se connecter</AppButton>
    </Form>

    <p class="mt-6 text-center text-sm text-muted">
        <Link href="/forgot-password" class="hover:text-foreground">Mot de passe oublié ?</Link>
        <template v-if="canRegister">
            <span class="mx-2" aria-hidden="true">·</span>
            <Link href="/register" class="hover:text-foreground">Créer un compte</Link>
        </template>
    </p>
</template>
