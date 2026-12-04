<script setup lang="ts">
import UserForm from '@/components/UserForm.vue';
import AppLayout from '@/layouts/AppLayout.vue';
import type { SiteOption, UserFormValues } from '@/types';

defineOptions({ layout: AppLayout });

defineProps<{ user: UserFormValues; siteChoices: SiteOption[] }>();
</script>

<template>
    <header>
        <h1 class="text-xl font-semibold tracking-tight">Inviter un utilisateur</h1>
        <p class="text-sm text-muted-foreground">
            La personne reçoit un e-mail avec un lien valable 7 jours pour choisir son mot de passe. Le lien est aussi
            copiable depuis la liste des utilisateurs.
        </p>
    </header>

    <div class="pt-2">
        <UserForm :user="user" :sites="siteChoices" action="/users" method="post" submit-label="Envoyer l'invitation" />
    </div>
</template>
