<script setup lang="ts">
import EmptyState from '@/components/EmptyState.vue';
import StatusPageSiteShortcuts from '@/components/StatusPageSiteShortcuts.vue';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/table';
import AppLayout from '@/layouts/AppLayout.vue';
import type { StatusPageSummary } from '@/types/monitoring';
import { Link } from '@inertiajs/vue3';
import { ExternalLink, Plus } from '@lucide/vue';

defineOptions({ layout: AppLayout });

defineProps<{ pages: StatusPageSummary[]; uncoveredSites: { id: number; name: string }[] }>();
</script>

<template>
    <header class="flex items-center justify-between gap-4">
        <div>
            <h1 class="text-xl font-semibold tracking-tight">Pages de statut</h1>
            <p class="text-sm text-muted-foreground">
                Informez vos utilisateurs de l'état de vos services sur une page publique.
            </p>
        </div>
        <div v-if="pages.length" class="flex flex-wrap items-center justify-end gap-2">
            <StatusPageSiteShortcuts :sites="uncoveredSites" />
            <Button as-child>
                <Link href="/status-pages/create"><Plus /> Créer une page</Link>
            </Button>
        </div>
    </header>

    <EmptyState
        v-if="!pages.length"
        title="Aucune page de statut"
        description="Créez une page publique qui présente la disponibilité de vos services."
    >
        <div class="flex flex-wrap items-center justify-center gap-2">
            <StatusPageSiteShortcuts :sites="uncoveredSites" />
            <Button as-child>
                <Link href="/status-pages/create"><Plus /> Créer une page</Link>
            </Button>
        </div>
    </EmptyState>

    <div v-else class="overflow-x-auto rounded-xl border">
        <Table>
            <TableHeader>
                <TableRow>
                    <TableHead class="pl-4">Titre</TableHead>
                    <TableHead>Adresse</TableHead>
                    <TableHead>État</TableHead>
                    <TableHead class="pr-4"><span class="sr-only">Actions</span></TableHead>
                </TableRow>
            </TableHeader>
            <TableBody>
                <TableRow v-for="page in pages" :key="page.slug">
                    <TableCell class="pl-4 font-medium">{{ page.title }}</TableCell>
                    <TableCell class="font-mono text-xs text-muted-foreground">{{ page.url }}</TableCell>
                    <TableCell>
                        <div class="flex flex-wrap gap-1.5">
                            <Badge :variant="page.published ? 'secondary' : 'outline'">
                                {{ page.published ? 'Publiée' : 'Brouillon' }}
                            </Badge>
                            <Badge v-if="page.importBatchId" variant="outline">Importée</Badge>
                        </div>
                    </TableCell>
                    <TableCell class="pr-4">
                        <div class="flex items-center justify-end gap-2">
                            <Button v-if="page.published" variant="ghost" size="sm" as-child>
                                <a :href="page.url" target="_blank" rel="noopener noreferrer">
                                    Voir <ExternalLink />
                                </a>
                            </Button>
                            <Button variant="outline" size="sm" as-child>
                                <Link :href="`/status-pages/${page.slug}/edit`">Modifier</Link>
                            </Button>
                        </div>
                    </TableCell>
                </TableRow>
            </TableBody>
        </Table>
    </div>
</template>
