<script setup lang="ts">
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import AppLayout from '@/layouts/AppLayout.vue';
import type { UserRow } from '@/types';
import { Form, Link, router } from '@inertiajs/vue3';
import { Plus } from '@lucide/vue';
import { ref } from 'vue';

defineOptions({ layout: AppLayout });

defineProps<{ users: UserRow[] }>();

const confirmingDeletion = ref<number | null>(null);
const copiedUserId = ref<number | null>(null);
let copiedTimeout: ReturnType<typeof setTimeout> | undefined;

const roleLabels = { manager: 'Gestionnaire', viewer: 'Lecteur' };

async function copyInvitation(user: UserRow) {
    await navigator.clipboard.writeText(user.invitationUrl!);
    copiedUserId.value = user.id;
    clearTimeout(copiedTimeout);
    copiedTimeout = setTimeout(() => (copiedUserId.value = null), 2000);
}

function resendInvitation(user: UserRow) {
    router.post(`/users/${user.id}/invitation`, {}, { preserveScroll: true });
}
</script>

<template>
    <header class="flex items-center justify-between gap-4">
        <div>
            <h1 class="text-xl font-semibold tracking-tight">Utilisateurs</h1>
            <p class="text-sm text-muted-foreground">Gérez les comptes et leurs accès aux sites.</p>
        </div>
        <Button as-child>
            <Link href="/users/create"><Plus /> Inviter un utilisateur</Link>
        </Button>
    </header>

    <ul class="divide-y overflow-hidden rounded-xl border bg-card">
        <li v-for="user in users" :key="user.id" class="space-y-3 px-4 py-4">
            <div class="flex flex-wrap items-start justify-between gap-x-4 gap-y-2">
                <div class="min-w-0">
                    <p class="truncate text-sm font-medium">
                        {{ user.name }}
                        <span v-if="user.isCurrent" class="font-normal text-muted-foreground">(vous)</span>
                    </p>
                    <p class="truncate text-sm text-muted-foreground">{{ user.email }}</p>
                </div>
                <div class="flex flex-wrap items-center gap-2">
                    <Badge v-if="user.invitationUrl" variant="outline">Invitation en attente</Badge>
                    <Badge :variant="user.isAdmin ? 'default' : 'secondary'">
                        {{ user.isAdmin ? 'Administrateur' : 'Membre' }}
                    </Badge>
                </div>
            </div>

            <div v-if="!user.isAdmin" class="flex flex-wrap gap-1.5">
                <span v-if="!user.sites.length" class="text-sm text-muted-foreground">Aucun site</span>
                <Badge v-for="site in user.sites" :key="site.id" variant="outline">
                    {{ site.name }} - {{ roleLabels[site.role] }}
                </Badge>
            </div>

            <div class="flex flex-wrap items-center gap-2">
                <template v-if="user.invitationUrl">
                    <Button variant="outline" size="sm" @click="copyInvitation(user)">
                        {{ copiedUserId === user.id ? 'Lien copié' : 'Copier le lien' }}
                    </Button>
                    <Button variant="outline" size="sm" @click="resendInvitation(user)">Renvoyer l'invitation</Button>
                </template>
                <Button variant="outline" size="sm" as-child>
                    <Link :href="`/users/${user.id}/edit`">Modifier</Link>
                </Button>
                <template v-if="!user.isCurrent">
                    <Button
                        v-if="confirmingDeletion !== user.id"
                        variant="ghost"
                        size="sm"
                        class="text-destructive hover:text-destructive"
                        @click="confirmingDeletion = user.id"
                    >
                        Supprimer
                    </Button>
                    <Form
                        v-else
                        :action="`/users/${user.id}`"
                        method="delete"
                        class="flex flex-wrap items-center gap-2"
                        #default="{ processing }"
                        @success="confirmingDeletion = null"
                    >
                        <span class="text-sm text-muted-foreground">Suppression définitive.</span>
                        <Button type="submit" variant="destructive" size="sm" :disabled="processing">
                            Confirmer la suppression
                        </Button>
                        <Button type="button" variant="ghost" size="sm" @click="confirmingDeletion = null">
                            Annuler
                        </Button>
                    </Form>
                </template>
            </div>
        </li>
    </ul>
</template>
