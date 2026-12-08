<script setup lang="ts">
import MonitorStateBadge from '@/components/MonitorStateBadge.vue';
import { announcementKinds, announcementTones, formatAvailability, formatInstant, overallMeta } from '@/lib/monitoring';
import type { PublicStatus, PublicStatusDay } from '@/types/monitoring';
import { Head } from '@inertiajs/vue3';
import { computed } from 'vue';

const props = defineProps<{ status: PublicStatus }>();

const dayColors: Record<PublicStatusDay['status'], string> = {
    up: 'bg-success',
    down: 'bg-destructive',
    partial: 'bg-chart-3',
    unknown: 'bg-muted-foreground/40',
};

const dayLabels: Record<PublicStatusDay['status'], string> = {
    up: 'Opérationnel',
    down: 'En panne',
    partial: 'Partiellement dégradé',
    unknown: 'Aucune donnée',
};

const emptyDay = (day: string): PublicStatusDay => ({
    day,
    up: 0,
    down: 0,
    unknown: 0,
    availability: null,
    status: 'unknown',
});

const anchor = computed(() => {
    const days = props.status.groups.flatMap((group) => group.services.flatMap((service) => service.days));

    return (
        days
            .map((day) => day.day)
            .sort()
            .at(-1) ?? new Date(props.status.generatedAt).toISOString().slice(0, 10)
    );
});

function timeline(days: PublicStatusDay[]): PublicStatusDay[] {
    const known = new Map(days.map((day) => [day.day, day]));
    const end = Date.parse(`${anchor.value}T00:00:00Z`);

    return Array.from({ length: 90 }, (_, index) => {
        const day = new Date(end - (89 - index) * 86_400_000).toISOString().slice(0, 10);

        return known.get(day) ?? emptyDay(day);
    });
}

function dayTitle(day: PublicStatusDay): string {
    const date = new Date(`${day.day}T00:00:00Z`).toLocaleDateString('fr-FR', { dateStyle: 'long', timeZone: 'UTC' });

    return `${date} : ${dayLabels[day.status]}${day.availability === null ? '' : ` (${formatAvailability(day.availability)})`}`;
}

const overall = computed(() => overallMeta[props.status.overall]);
</script>

<template>
    <Head :title="status.title" />

    <div class="min-h-screen bg-background text-foreground">
        <main class="mx-auto max-w-3xl space-y-8 px-4 py-10 sm:px-6">
            <header class="flex items-center gap-4">
                <img v-if="status.logoUrl" :src="status.logoUrl" :alt="status.title" class="h-10 w-auto" />
                <div class="min-w-0">
                    <h1 class="text-2xl font-semibold tracking-tight">{{ status.title }}</h1>
                    <p v-if="status.description" class="text-sm text-muted-foreground">{{ status.description }}</p>
                </div>
            </header>

            <div :class="['rounded-xl border px-5 py-4 text-lg font-semibold', overall.banner]" role="status">
                {{ overall.label }}
            </div>

            <section v-if="status.announcements.length" class="space-y-3" aria-label="Annonces">
                <article
                    v-for="item in status.announcements"
                    :key="`${item.title}-${item.publishedAt}`"
                    :class="['rounded-xl border border-l-4 p-4', announcementTones[item.kind].accent]"
                >
                    <div class="flex flex-wrap items-center gap-2">
                        <span
                            :class="[
                                'rounded-full border px-2 py-0.5 text-xs font-medium',
                                announcementTones[item.kind].badge,
                            ]"
                        >
                            {{ announcementKinds[item.kind] }}
                        </span>
                        <h2 class="text-sm font-semibold">{{ item.title }}</h2>
                        <time class="text-xs text-muted-foreground">{{ formatInstant(item.publishedAt) }}</time>
                    </div>
                    <p v-if="item.body" class="mt-2 text-sm whitespace-pre-line text-muted-foreground">
                        {{ item.body }}
                    </p>
                </article>
            </section>

            <section v-if="status.maintenances.length" class="space-y-3" aria-label="Maintenances">
                <h2 class="text-sm font-semibold">Maintenances</h2>
                <ul class="divide-y rounded-xl border">
                    <li
                        v-for="item in status.maintenances"
                        :key="`${item.title}-${item.service}-${item.startsAt}`"
                        class="flex gap-3 p-3 text-sm"
                    >
                        <span class="mt-1.5 size-2 shrink-0 rounded-full bg-chart-5" aria-hidden="true" />
                        <div class="min-w-0">
                            <p class="flex flex-wrap items-center gap-2 font-medium">
                                {{ item.title }}
                                <span
                                    v-if="item.inProgress"
                                    class="rounded-full border border-chart-5/40 bg-chart-5/10 px-2 py-0.5 text-xs font-medium text-chart-5"
                                    >En cours</span
                                >
                            </p>
                            <p class="text-xs text-muted-foreground">
                                {{ item.service }} : du {{ formatInstant(item.startsAt) }} au
                                {{ formatInstant(item.endsAt) }}
                            </p>
                        </div>
                    </li>
                </ul>
            </section>

            <p
                v-if="!status.groups.length"
                class="rounded-xl border border-dashed px-6 py-10 text-center text-sm text-muted-foreground"
            >
                Aucun service n'est affiché pour le moment.
            </p>

            <section
                v-for="group in status.groups"
                :key="group.name"
                class="space-y-3"
                :aria-label="group.name || 'Services'"
            >
                <h2 v-if="group.name" class="text-sm font-semibold">{{ group.name }}</h2>
                <ul class="divide-y rounded-xl border">
                    <li v-for="service in group.services" :key="service.name" class="space-y-3 p-4">
                        <div class="flex flex-wrap items-center justify-between gap-2">
                            <p class="font-medium">{{ service.name }}</p>
                            <MonitorStateBadge :state="service.state" />
                        </div>
                        <ul class="flex h-8 gap-px">
                            <li
                                v-for="day in timeline(service.days)"
                                :key="day.day"
                                :title="dayTitle(day)"
                                :class="['min-w-0 flex-1 rounded-xs', dayColors[day.status]]"
                            >
                                <span class="sr-only">{{ dayTitle(day) }}</span>
                            </li>
                        </ul>
                        <div class="flex justify-between text-xs text-muted-foreground">
                            <span>90 jours</span>
                            <span>
                                {{ formatAvailability(service.availability30d) }}
                                <template v-if="service.availability30d !== null"> sur 30 jours</template>
                            </span>
                            <span>Aujourd'hui</span>
                        </div>
                    </li>
                </ul>
            </section>

            <section class="space-y-3" aria-label="Incidents récents">
                <h2 class="text-sm font-semibold">Incidents des 14 derniers jours</h2>
                <p v-if="!status.incidents.length" class="text-sm text-muted-foreground">Aucun incident récent.</p>
                <ul v-else class="divide-y rounded-xl border">
                    <li
                        v-for="incident in status.incidents"
                        :key="`${incident.service}-${incident.startedAt}`"
                        class="flex flex-wrap items-center justify-between gap-2 p-3 text-sm"
                    >
                        <span class="flex items-center gap-2 font-medium">
                            <span
                                :class="['size-2 rounded-full', incident.endedAt ? 'bg-success' : 'bg-destructive']"
                                aria-hidden="true"
                            />
                            {{ incident.service }}
                        </span>
                        <span class="flex flex-wrap items-center gap-2 text-xs text-muted-foreground">
                            {{ formatInstant(incident.startedAt) }}
                            <span
                                v-if="incident.endedAt"
                                class="rounded-full border border-success/40 bg-success/10 px-2 py-0.5 font-medium text-success"
                                >Rétabli le {{ formatInstant(incident.endedAt) }}</span
                            >
                            <span
                                v-else
                                class="rounded-full border border-destructive/40 bg-destructive/10 px-2 py-0.5 font-medium text-destructive"
                                >En cours</span
                            >
                        </span>
                    </li>
                </ul>
            </section>

            <footer class="border-t pt-4 text-xs text-muted-foreground">
                Mis à jour le {{ formatInstant(status.generatedAt) }}.
            </footer>
        </main>
    </div>
</template>
