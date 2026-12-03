<script setup lang="ts">
import SiteFields from '@/components/SiteFields.vue';
import { Button } from '@/components/ui/button';
import { Card, CardContent } from '@/components/ui/card';
import AppLayout from '@/layouts/AppLayout.vue';
import type { SiteFormValues } from '@/types';
import { Form, Link } from '@inertiajs/vue3';

defineOptions({ layout: AppLayout });

defineProps<{ site: SiteFormValues }>();
</script>

<template>
    <h1 class="text-2xl font-semibold">Ajouter un site</h1>

    <Card>
        <CardContent>
            <Form action="/sites" method="post" class="space-y-6" #default="{ errors, processing }">
                <SiteFields :site="site" :errors="errors" />
                <div class="flex gap-3">
                    <Button type="submit" :disabled="processing">Créer le site</Button>
                    <Button as-child variant="secondary">
                        <Link href="/sites">Annuler</Link>
                    </Button>
                </div>
            </Form>
        </CardContent>
    </Card>
</template>
