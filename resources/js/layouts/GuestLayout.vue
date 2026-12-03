<script setup lang="ts">
import AppLogo from '@/components/AppLogo.vue';
import StatusAlert from '@/components/StatusAlert.vue';
import { EyeOff, Server, ShieldCheck } from '@lucide/vue';

const promises = [
    { icon: ShieldCheck, text: 'Aucun cookie, aucun bandeau de consentement à afficher.' },
    { icon: EyeOff, text: "Aucune adresse IP stockée, pas de suivi d'un jour à l'autre." },
    { icon: Server, text: 'Hébergé chez vous : les données restent sur votre serveur.' },
];

const pulse =
    'M0 150 L70 150 L95 130 L120 150 L170 150 L190 60 L215 205 L240 110 L262 150 L340 150 L360 95 L385 150 L480 150';
</script>

<template>
    <div class="grid min-h-screen bg-card lg:grid-cols-[minmax(0,1fr)_minmax(0,1.1fr)]">
        <div class="flex flex-col px-6 py-8 sm:px-12">
            <AppLogo />

            <main class="flex flex-1 items-center justify-center py-12">
                <div class="w-full max-w-sm space-y-6">
                    <StatusAlert />
                    <slot />
                </div>
            </main>
        </div>

        <aside
            class="relative hidden overflow-hidden bg-primary p-12 text-primary-foreground lg:flex lg:flex-col lg:justify-between dark:bg-[#2a1d66]"
            aria-label="Pulsamet"
        >
            <svg
                class="pulse -mx-12 w-[calc(100%+6rem)] text-white"
                viewBox="0 0 480 260"
                fill="none"
                aria-hidden="true"
            >
                <path :d="pulse" stroke="currentColor" stroke-opacity="0.18" stroke-width="2" />
                <path
                    class="pulse-line"
                    :d="pulse"
                    stroke="currentColor"
                    stroke-width="3"
                    stroke-linecap="round"
                    stroke-linejoin="round"
                    pathLength="1"
                />
            </svg>

            <div class="max-w-md space-y-8">
                <p class="text-3xl leading-tight font-semibold tracking-tight text-balance">
                    Mesurez votre audience sans suivre vos visiteurs.
                </p>
                <ul class="space-y-3 text-sm text-white/80">
                    <li v-for="promise in promises" :key="promise.text" class="flex items-start gap-3">
                        <component :is="promise.icon" class="mt-0.5 size-4 shrink-0 text-white" aria-hidden="true" />
                        {{ promise.text }}
                    </li>
                </ul>
            </div>
        </aside>
    </div>
</template>

<style scoped>
.pulse-line {
    stroke-dasharray: 1;
    stroke-dashoffset: 0;
}

@media (prefers-reduced-motion: no-preference) {
    .pulse-line {
        animation: draw 1.6s cubic-bezier(0.65, 0, 0.35, 1) both;
    }
}

@keyframes draw {
    from {
        stroke-dashoffset: 1;
    }
}
</style>
