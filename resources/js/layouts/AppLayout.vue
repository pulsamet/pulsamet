<script setup lang="ts">
import AppLogo from '../components/AppLogo.vue';
import { Link, router, usePage } from '@inertiajs/vue3';
import { computed, ref } from 'vue';
import { navigation } from '../navigation';
import type { SharedProps } from '../types';

const page = usePage<SharedProps>();
const menuOpen = ref(false);

const sites = computed(() => page.props.sites);
const user = computed(() => page.props.auth.user);
const isDashboard = computed(() => page.component.startsWith('Dashboard/'));

const currentSite = computed(() => {
    const id = Number(/^\/sites\/(\d+)/.exec(page.url)?.[1]);

    return sites.value.find((site) => site.id === id) ?? sites.value[0];
});

const items = computed(() =>
    navigation.map((item) => {
        const href = currentSite.value ? item.href(currentSite.value) : undefined;

        return { label: item.label, href, active: href !== undefined && page.url.startsWith(href) };
    }),
);

function switchSite(event: Event) {
    const id = (event.target as HTMLSelectElement).value;
    const section = /^\/sites\/\d+\/(overview|realtime|pages|acquisition|audience|events|edit)/.exec(page.url)?.[1];

    menuOpen.value = false;
    router.visit(`/sites/${id}/${section ?? 'overview'}`);
}
</script>

<template>
    <div class="min-h-screen lg:flex">
        <header class="flex items-center justify-between border-b border-border bg-surface px-4 py-3 lg:hidden">
            <AppLogo />
            <button
                type="button"
                class="rounded-lg border border-border px-3 py-1.5 text-sm"
                :aria-expanded="menuOpen"
                aria-controls="sidebar"
                @click="menuOpen = !menuOpen"
            >
                Menu
            </button>
        </header>

        <aside
            id="sidebar"
            :class="[
                'w-full shrink-0 flex-col border-b border-border bg-surface p-4 lg:sticky lg:top-0 lg:flex lg:h-screen lg:w-64 lg:border-r lg:border-b-0',
                menuOpen ? 'flex' : 'hidden',
            ]"
        >
            <p class="mb-6 hidden lg:block"><AppLogo /></p>

            <div v-if="sites.length" class="mb-6">
                <label for="site-switcher" class="mb-1.5 block text-xs font-medium text-muted">Site</label>
                <select
                    id="site-switcher"
                    class="block w-full rounded-lg border border-border bg-background px-3 py-2 text-sm focus:ring-2 focus:ring-accent focus:outline-none"
                    :value="currentSite?.id"
                    @change="switchSite"
                >
                    <option v-for="site in sites" :key="site.id" :value="site.id">{{ site.name }}</option>
                </select>
            </div>

            <nav class="flex-1 space-y-1" aria-label="Navigation principale">
                <template v-for="item in items" :key="item.label">
                    <Link
                        v-if="item.href"
                        :href="item.href"
                        :class="[
                            'block rounded-lg px-3 py-2 text-sm transition',
                            item.active
                                ? 'bg-accent/15 text-foreground'
                                : 'text-muted hover:bg-background hover:text-foreground',
                        ]"
                        @click="menuOpen = false"
                    >
                        {{ item.label }}
                    </Link>
                    <span
                        v-else
                        class="block cursor-not-allowed rounded-lg px-3 py-2 text-sm text-muted/50"
                        aria-disabled="true"
                    >
                        {{ item.label }}
                    </span>
                </template>
                <Link
                    href="/sites"
                    class="mt-4 block rounded-lg px-3 py-2 text-sm text-muted transition hover:bg-background hover:text-foreground"
                    @click="menuOpen = false"
                >
                    Tous les sites
                </Link>
            </nav>

            <div class="mt-6 border-t border-border pt-4">
                <p v-if="user" class="truncate text-sm font-medium">{{ user.name }}</p>
                <p v-if="user" class="truncate text-xs text-muted">{{ user.email }}</p>
                <Link
                    href="/logout"
                    method="post"
                    as="button"
                    class="mt-3 text-sm text-muted transition hover:text-foreground"
                >
                    Se déconnecter
                </Link>
                <p v-if="page.props.geoipAttribution" class="mt-4 text-xs text-muted">
                    Géolocalisation IP par
                    <a
                        href="https://db-ip.com"
                        class="underline transition hover:text-foreground"
                        target="_blank"
                        rel="noopener noreferrer"
                        >DB-IP</a
                    >
                </p>
            </div>
        </aside>

        <main class="min-w-0 flex-1 px-4 py-8 sm:px-8">
            <div :class="['mx-auto', isDashboard ? 'max-w-6xl' : 'max-w-4xl']">
                <p
                    v-if="page.props.status"
                    class="mb-6 rounded-lg border border-success/30 bg-success/10 px-4 py-3 text-sm text-success"
                    role="status"
                >
                    {{ page.props.status }}
                </p>

                <slot />
            </div>
        </main>
    </div>
</template>
