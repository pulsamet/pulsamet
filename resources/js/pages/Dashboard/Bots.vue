<script setup lang="ts">
import DashboardHeader from '@/components/DashboardHeader.vue';
import CopyButton from '@/components/CopyButton.vue';
import StatCard from '@/components/StatCard.vue';
import StatsBoundary from '@/components/StatsBoundary.vue';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/table';
import AppLayout from '@/layouts/AppLayout.vue';
import { formatDateTime, formatNumber } from '@/lib/format';
import type { BotsStats, DashboardPeriod, DashboardSite, Unavailable } from '@/types/dashboard';

defineOptions({ layout: AppLayout });

defineProps<{
    site: DashboardSite;
    period: DashboardPeriod;
    stats?: BotsStats | Unavailable;
}>();
</script>

<template>
    <DashboardHeader :site="site" title="Bots" :period="period" />

    <StatsBoundary name="stats" :value="stats">
        <template #default="{ data }">
            <div class="space-y-6">
                <p class="text-sm text-muted-foreground">
                    Passages de robots détectés par leur user-agent ou par un navigateur automatisé. Ils ne sont pas
                    comptés dans les statistiques. Seuls les robots qui exécutent le JavaScript du script de suivi
                    peuvent apparaître ici.
                </p>

                <section class="overflow-hidden rounded-xl border bg-card" aria-label="Passages de robots">
                    <div class="grid grid-cols-2 gap-px bg-border">
                        <StatCard label="Passages" :value="formatNumber(data.hits)" />
                        <StatCard label="Robots" :value="formatNumber(data.bots.length)" />
                    </div>
                </section>

                <div class="grid gap-6 xl:grid-cols-2">
                    <Card>
                        <CardHeader>
                            <CardTitle>Robots</CardTitle>
                        </CardHeader>
                        <CardContent>
                            <p v-if="!data.bots.length" class="py-8 text-center text-sm text-muted-foreground">
                                Aucun robot détecté sur cette période.
                            </p>
                            <div
                                v-else
                                class="max-h-100 overflow-auto overscroll-contain [&>[data-slot=table-container]]:overflow-visible"
                            >
                                <Table>
                                    <TableHeader class="sticky top-0 z-10 bg-card">
                                        <TableRow class="hover:bg-transparent">
                                            <TableHead>Robot</TableHead>
                                            <TableHead class="text-right">Passages</TableHead>
                                            <TableHead class="text-right">Pages</TableHead>
                                            <TableHead class="text-right whitespace-nowrap">Dernier passage</TableHead>
                                        </TableRow>
                                    </TableHeader>
                                    <TableBody>
                                        <TableRow v-for="bot in data.bots" :key="bot.name">
                                            <TableCell class="max-w-48 truncate" :title="bot.name">
                                                <span v-if="bot.name === ''" class="text-muted-foreground">
                                                    Sans user-agent
                                                </span>
                                                <template v-else>{{ bot.name }}</template>
                                            </TableCell>
                                            <TableCell class="text-right tabular-nums">
                                                {{ formatNumber(bot.hits) }}
                                            </TableCell>
                                            <TableCell class="text-right tabular-nums">
                                                {{ formatNumber(bot.pages) }}
                                            </TableCell>
                                            <TableCell class="text-right whitespace-nowrap tabular-nums">
                                                {{ formatDateTime(bot.lastSeenAt, site.timezone) }}
                                            </TableCell>
                                        </TableRow>
                                    </TableBody>
                                </Table>
                            </div>
                        </CardContent>
                    </Card>

                    <Card>
                        <CardHeader>
                            <CardTitle>Pages visitées</CardTitle>
                        </CardHeader>
                        <CardContent>
                            <p v-if="!data.pages.length" class="py-8 text-center text-sm text-muted-foreground">
                                Aucune page visitée par des robots sur cette période.
                            </p>
                            <div
                                v-else
                                class="max-h-100 overflow-auto overscroll-contain [&>[data-slot=table-container]]:overflow-visible"
                            >
                                <Table>
                                    <TableHeader class="sticky top-0 z-10 bg-card">
                                        <TableRow class="hover:bg-transparent">
                                            <TableHead>Page</TableHead>
                                            <TableHead class="text-right">Passages</TableHead>
                                        </TableRow>
                                    </TableHeader>
                                    <TableBody>
                                        <TableRow v-for="page in data.pages" :key="page.path">
                                            <TableCell class="max-w-0 truncate" :title="page.path">
                                                {{ page.path }}
                                            </TableCell>
                                            <TableCell class="text-right tabular-nums">
                                                {{ formatNumber(page.hits) }}
                                            </TableCell>
                                        </TableRow>
                                    </TableBody>
                                </Table>
                            </div>
                        </CardContent>
                    </Card>
                </div>

                <Card>
                    <CardHeader>
                        <CardTitle>Adresses IP</CardTitle>
                        <CardDescription>
                            Pour bloquer un robot sur votre serveur ou votre pare-feu. Les passages « Sans interaction »
                            peuvent venir d'une vraie personne.
                        </CardDescription>
                    </CardHeader>
                    <CardContent>
                        <p v-if="!data.addresses.length" class="py-8 text-center text-sm text-muted-foreground">
                            Aucune adresse IP enregistrée sur cette période.
                        </p>
                        <div
                            v-else
                            class="max-h-100 overflow-auto overscroll-contain [&>[data-slot=table-container]]:overflow-visible"
                        >
                            <Table>
                                <TableHeader class="sticky top-0 z-10 bg-card">
                                    <TableRow class="hover:bg-transparent">
                                        <TableHead>Adresse IP</TableHead>
                                        <TableHead>Robots</TableHead>
                                        <TableHead class="text-right">Passages</TableHead>
                                        <TableHead class="text-right whitespace-nowrap">Dernier passage</TableHead>
                                    </TableRow>
                                </TableHeader>
                                <TableBody>
                                    <TableRow v-for="address in data.addresses" :key="address.ip">
                                        <TableCell>
                                            <span class="font-mono whitespace-nowrap select-all">{{ address.ip }}</span>
                                        </TableCell>
                                        <TableCell class="max-w-64 truncate" :title="address.bots">
                                            <span v-if="address.bots === ''" class="text-muted-foreground">
                                                Sans user-agent
                                            </span>
                                            <template v-else>{{ address.bots }}</template>
                                        </TableCell>
                                        <TableCell class="text-right tabular-nums">
                                            {{ formatNumber(address.hits) }}
                                        </TableCell>
                                        <TableCell class="text-right whitespace-nowrap tabular-nums">
                                            {{ formatDateTime(address.lastSeenAt, site.timezone) }}
                                        </TableCell>
                                    </TableRow>
                                </TableBody>
                            </Table>
                        </div>
                    </CardContent>
                </Card>

                <Card>
                    <CardHeader>
                        <CardTitle>Derniers passages</CardTitle>
                    </CardHeader>
                    <CardContent>
                        <p v-if="!data.recent.length" class="py-8 text-center text-sm text-muted-foreground">
                            Aucun passage de robot sur cette période.
                        </p>
                        <div
                            v-else
                            class="max-h-100 overflow-auto overscroll-contain [&>[data-slot=table-container]]:overflow-visible"
                        >
                            <Table>
                                <TableHeader class="sticky top-0 z-10 bg-card">
                                    <TableRow class="hover:bg-transparent">
                                        <TableHead class="whitespace-nowrap">Date</TableHead>
                                        <TableHead>Robot</TableHead>
                                        <TableHead>Page</TableHead>
                                        <TableHead>User-agent et adresse IP</TableHead>
                                    </TableRow>
                                </TableHeader>
                                <TableBody>
                                    <TableRow
                                        v-for="(visit, index) in data.recent"
                                        :key="`${visit.occurredAt}-${index}`"
                                    >
                                        <TableCell class="whitespace-nowrap tabular-nums">
                                            {{ formatDateTime(visit.occurredAt, site.timezone) }}
                                        </TableCell>
                                        <TableCell class="max-w-48 truncate" :title="visit.bot">
                                            <span v-if="visit.bot === ''" class="text-muted-foreground">
                                                Sans user-agent
                                            </span>
                                            <template v-else>{{ visit.bot }}</template>
                                        </TableCell>
                                        <TableCell class="max-w-64 truncate" :title="visit.path">
                                            {{ visit.path }}
                                        </TableCell>
                                        <TableCell class="max-w-xl">
                                            <div v-if="visit.userAgent" class="flex items-center gap-1">
                                                <span class="truncate" :title="visit.userAgent">{{
                                                    visit.userAgent
                                                }}</span>
                                                <CopyButton :text="visit.userAgent" label="Copier le user-agent" />
                                            </div>
                                            <span v-else class="text-muted-foreground">
                                                {{
                                                    visit.userAgent === ''
                                                        ? 'User-agent vide'
                                                        : 'User-agent non enregistré'
                                                }}
                                            </span>
                                            <span class="block font-mono text-xs text-muted-foreground select-all">
                                                {{ visit.ip ?? 'Adresse IP non enregistrée' }}
                                            </span>
                                        </TableCell>
                                    </TableRow>
                                </TableBody>
                            </Table>
                        </div>
                    </CardContent>
                </Card>
            </div>
        </template>
    </StatsBoundary>
</template>
