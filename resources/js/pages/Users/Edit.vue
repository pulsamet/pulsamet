<script setup lang="ts">
import UserForm from '@/components/UserForm.vue';
import AppLayout from '@/layouts/AppLayout.vue';
import type { SiteOption, UserFormValues } from '@/types';

defineOptions({ layout: AppLayout });

const props = defineProps<{ user: UserFormValues & { id: number }; siteChoices: SiteOption[] }>();
</script>

<template>
    <header>
        <h1 class="text-xl font-semibold tracking-tight">Modifier {{ props.user.name }}</h1>
        <p class="text-sm text-muted-foreground">Changez le rôle et les accès de cet utilisateur.</p>
    </header>

    <div class="pt-2">
        <UserForm
            :user="user"
            :sites="siteChoices"
            :action="`/users/${user.id}`"
            method="put"
            submit-label="Enregistrer"
        />
    </div>
</template>
