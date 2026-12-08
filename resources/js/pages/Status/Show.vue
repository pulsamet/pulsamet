<script setup lang="ts">
import MonitorStateBadge from '@/components/MonitorStateBadge.vue';
import { formatDuration } from '@/lib/format';
import { announcementKinds, announcementTones, formatAvailability, overallMeta } from '@/lib/monitoring';
import type { PublicStatus, PublicStatusDay } from '@/types/monitoring';
import { Head } from '@inertiajs/vue3';
import { computed } from 'vue';

const props = defineProps<{ status: PublicStatus }>();

const dayColors: Record<PublicStatusDay['status'], string> = {
    up: 'bg-success',
    down: 'bg-destructive',
    partial: 'bg-chart-3',
    unknown: 'bg-muted',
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

const instant = (value: string | number) => (typeof value === 'number' ? value : Date.parse(value));

const outage = (startedAt: string | number, endedAt: string | number) =>
    formatDuration(Math.max(60, (instant(endedAt) - instant(startedAt)) / 1000));

const serviceCount = computed(() => props.status.groups.reduce((total, group) => total + group.services.length, 0));

const thisYear = new Intl.DateTimeFormat('fr-FR', {
    day: 'numeric',
    month: 'short',
    hour: '2-digit',
    minute: '2-digit',
});
const otherYear = new Intl.DateTimeFormat('fr-FR', { dateStyle: 'medium', timeStyle: 'short' });
const clockFormat = new Intl.DateTimeFormat('fr-FR', { hour: '2-digit', minute: '2-digit' });

const when = (value: string | number) => {
    const date = new Date(instant(value));

    return (date.getFullYear() === new Date().getFullYear() ? thisYear : otherYear).format(date);
};

const clock = (value: string | number) => clockFormat.format(new Date(instant(value)));
</script>

<template>
    <Head :title="status.title" />

    <div class="min-h-screen bg-background text-foreground">
        <main class="mx-auto max-w-3xl px-4 py-12 sm:px-6">
            <header class="flex items-center gap-4">
                <img v-if="status.logoUrl" :src="status.logoUrl" :alt="status.title" class="h-10 w-auto" />
                <div class="min-w-0">
                    <h1 class="text-2xl font-semibold tracking-tight">{{ status.title }}</h1>
                    <p v-if="status.description" class="text-sm text-muted-foreground">{{ status.description }}</p>
                </div>
            </header>

            <section class="mt-10 border-y py-8" role="status">
                <p class="flex items-center gap-3 text-2xl font-semibold tracking-tight sm:text-3xl">
                    <span :class="['size-3.5 shrink-0 rounded-full', overall.dot]" aria-hidden="true" />
                    {{ overall.label }}
                </p>
                <p class="mt-2 text-sm text-muted-foreground">
                    <template v-if="serviceCount">
                        {{ serviceCount }} {{ serviceCount > 1 ? 'services surveillés' : 'service surveillé' }},
                    </template>
                    mis à jour à {{ clock(status.generatedAt) }}.
                </p>
            </section>

            <section v-if="status.announcements.length" class="mt-10" aria-labelledby="announcements">
                <h2 id="announcements" class="text-sm font-semibold">Annonces</h2>
                <ol class="mt-2 divide-y">
                    <li
                        v-for="item in status.announcements"
                        :key="`${item.title}-${item.publishedAt}`"
                        class="grid gap-1 py-4 sm:grid-cols-[8rem_minmax(0,1fr)] sm:gap-6"
                    >
                        <time class="text-sm text-muted-foreground tabular-nums">{{ when(item.publishedAt) }}</time>
                        <div>
                            <p :class="['text-xs font-medium', announcementTones[item.kind]]">
                                {{ announcementKinds[item.kind] }}
                            </p>
                            <h3 class="mt-0.5 font-medium">{{ item.title }}</h3>
                            <p v-if="item.body" class="mt-1 text-sm whitespace-pre-line text-muted-foreground">
                                {{ item.body }}
                            </p>
                        </div>
                    </li>
                </ol>
            </section>

            <section v-if="status.maintenances.length" class="mt-10" aria-labelledby="maintenances">
                <h2 id="maintenances" class="text-sm font-semibold">Maintenances</h2>
                <ol class="mt-2 divide-y">
                    <li
                        v-for="item in status.maintenances"
                        :key="`${item.title}-${item.service}-${item.startsAt}`"
                        class="grid gap-1 py-4 sm:grid-cols-[8rem_minmax(0,1fr)] sm:gap-6"
                    >
                        <time class="text-sm text-muted-foreground tabular-nums">{{ when(item.startsAt) }}</time>
                        <div class="text-sm">
                            <p class="font-medium">
                                {{ item.title }}
                                <span v-if="item.inProgress" class="ml-1 font-normal text-chart-5">en cours</span>
                            </p>
                            <p class="text-muted-foreground">{{ item.service }}, jusqu'au {{ when(item.endsAt) }}</p>
                        </div>
                    </li>
                </ol>
            </section>

            <p v-if="!status.groups.length" class="mt-10 text-sm text-muted-foreground">
                Aucun service n'est affiché pour le moment.
            </p>

            <section
                v-for="group in status.groups"
                :key="group.name"
                class="mt-10"
                :aria-label="group.name || 'Services'"
            >
                <h2 v-if="group.name" class="text-sm font-semibold">{{ group.name }}</h2>
                <ul class="mt-2 divide-y">
                    <li v-for="service in group.services" :key="service.name" class="space-y-3 py-5">
                        <div class="flex flex-wrap items-baseline justify-between gap-x-4 gap-y-1">
                            <p class="font-medium">{{ service.name }}</p>
                            <div class="flex items-baseline gap-4">
                                <p class="text-sm text-muted-foreground tabular-nums">
                                    <template v-if="service.availability30d !== null">
                                        <span class="font-medium text-foreground">{{
                                            formatAvailability(service.availability30d)
                                        }}</span>
                                        sur 30 jours
                                    </template>
                                    <template v-else>{{ formatAvailability(null) }}</template>
                                </p>
                                <MonitorStateBadge :state="service.state" />
                            </div>
                        </div>
                        <ul class="flex h-9 gap-[2px]">
                            <li
                                v-for="(day, index) in timeline(service.days)"
                                :key="day.day"
                                :title="dayTitle(day)"
                                :class="[
                                    'min-w-0 flex-1 rounded-[1px]',
                                    dayColors[day.status],
                                    index < 60 && 'hidden sm:block',
                                ]"
                            >
                                <span class="sr-only">{{ dayTitle(day) }}</span>
                            </li>
                        </ul>
                        <div class="flex justify-between text-xs text-muted-foreground">
                            <span class="sm:hidden">Il y a 30 jours</span>
                            <span class="hidden sm:inline">Il y a 90 jours</span>
                            <span>Aujourd'hui</span>
                        </div>
                    </li>
                </ul>
            </section>

            <section class="mt-10" aria-labelledby="incidents">
                <h2 id="incidents" class="text-sm font-semibold">Incidents des 14 derniers jours</h2>
                <p v-if="!status.incidents.length" class="mt-2 text-sm text-muted-foreground">Aucun incident récent.</p>
                <ol v-else class="mt-2 divide-y">
                    <li
                        v-for="incident in status.incidents"
                        :key="`${incident.service}-${incident.startedAt}`"
                        class="grid gap-1 py-4 sm:grid-cols-[8rem_minmax(0,1fr)] sm:gap-6"
                    >
                        <time class="text-sm text-muted-foreground tabular-nums">{{ when(incident.startedAt) }}</time>
                        <div class="text-sm">
                            <p class="flex items-center gap-2 font-medium">
                                <span
                                    :class="[
                                        'size-2 shrink-0 rounded-full',
                                        incident.endedAt ? 'bg-success' : 'bg-destructive',
                                    ]"
                                    aria-hidden="true"
                                />
                                {{ incident.service }}
                            </p>
                            <p v-if="incident.endedAt" class="text-muted-foreground">
                                Interruption de {{ outage(incident.startedAt, incident.endedAt) }}, rétabli le
                                {{ when(incident.endedAt) }}
                            </p>
                            <p v-else class="text-destructive">Interruption en cours</p>
                        </div>
                    </li>
                </ol>
            </section>

            <footer class="mt-12 border-t pt-4 text-xs text-muted-foreground">
                Page de statut fournie par
                <a
                    href="https://github.com/pulsamet/pulsamet"
                    class="underline underline-offset-2 hover:text-foreground"
                    >Pulsamet</a
                >.
            </footer>
        </main>
    </div>
</template>
