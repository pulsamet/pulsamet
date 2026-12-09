<script setup lang="ts">
import SiteFields from '@/components/SiteFields.vue';
import { Button } from '@/components/ui/button';
import AppLayout from '@/layouts/AppLayout.vue';
import type { SiteFormValues } from '@/types';
import { Form, Link } from '@inertiajs/vue3';

defineOptions({ layout: AppLayout });

defineProps<{ site: SiteFormValues }>();
</script>

<template>
    <header>
        <h1 class="text-xl font-semibold tracking-tight">Ajouter un site</h1>
        <p class="text-sm text-muted-foreground">Le script de suivi sera disponible juste après la création.</p>
    </header>

    <Form action="/sites" method="post" class="space-y-8 pt-2" #default="{ errors, processing }">
        <SiteFields :site="site" :errors="errors" />
        <label class="flex items-start gap-2 text-sm">
            <input type="checkbox" name="monitor" value="true" checked class="mt-0.5 size-4 accent-primary" />
            <span>
                Surveiller aussi la disponibilité de ce site
                <span class="block text-muted-foreground">
                    Un contrôle régulier vérifie que la page d'accueil répond, et vous alerte en cas de panne.
                </span>
            </span>
        </label>
        <div class="flex gap-3 border-t pt-6">
            <Button type="submit" :disabled="processing">Créer le site</Button>
            <Button as-child variant="ghost">
                <Link href="/sites">Annuler</Link>
            </Button>
        </div>
    </Form>
</template>
