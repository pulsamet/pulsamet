<script setup lang="ts">
import AppLogo from '@/components/AppLogo.vue';
import SiteSwitcher from '@/components/SiteSwitcher.vue';
import StatusAlert from '@/components/StatusAlert.vue';
import {
    Sidebar,
    SidebarContent,
    SidebarFooter,
    SidebarGroup,
    SidebarGroupContent,
    SidebarGroupLabel,
    SidebarHeader,
    SidebarInset,
    SidebarMenu,
    SidebarMenuButton,
    SidebarMenuItem,
    SidebarProvider,
    SidebarTrigger,
} from '@/components/ui/sidebar';
import { navigation } from '@/navigation';
import type { SharedProps } from '@/types';
import { Link, router, usePage } from '@inertiajs/vue3';
import { Button } from '@/components/ui/button';
import { Separator } from '@/components/ui/separator';
import { useTheme } from '@/composables/useTheme';
import { BookOpen, ExternalLink, Globe, HeartPulse, LogOut, Moon, Settings, ShieldCheck, Sun } from '@lucide/vue';
import { useLocalStorage } from '@vueuse/core';
import { computed, watch } from 'vue';

const page = usePage<SharedProps>();
const { isDark, toggle: toggleTheme } = useTheme();

const sites = computed(() => page.props.sites);
const user = computed(() => page.props.auth.user);
const isWide = computed(
    () =>
        page.component.startsWith('Dashboard/') ||
        page.component.startsWith('Monitoring/') ||
        page.component === 'Documentation',
);

// Les pages hors d'un site (administration, liste des sites) gardent le dernier site consulté.
const lastSiteId = useLocalStorage('pulsamet:last-site', '');

const currentSite = computed(() => {
    const id = Number(/^\/sites\/(\d+)/.exec(page.url)?.[1] ?? lastSiteId.value);

    return sites.value.find((site) => site.id === id) ?? sites.value[0];
});

watch(currentSite, (site) => (lastSiteId.value = site ? String(site.id) : ''), { immediate: true });

const items = computed(() =>
    currentSite.value
        ? navigation
              .filter((item) => item.visible?.(currentSite.value!) ?? true)
              .map((item) => {
                  const href = item.href(currentSite.value!);

                  return { label: item.label, icon: item.icon, href, active: page.url.startsWith(href) };
              })
        : [],
);

const administration = [
    { label: 'Utilisateurs', href: '/users' },
    { label: 'Ressources', href: '/usage' },
    { label: 'Sauvegardes', href: '/backups' },
    { label: 'Nouveautés', href: '/changelog' },
];

const isAdministrationSection = (href: string) => {
    const path = page.url.split('?')[0];

    return path === href || path.startsWith(`${href}/`);
};

const isAdministration = computed(() => administration.some((section) => isAdministrationSection(section.href)));

const monitoringSections = [
    { label: 'Moniteurs', paths: ['/monitors', '/monitor-imports'], adminOnly: false },
    { label: 'Canaux', paths: ['/monitor-channels'], adminOnly: true },
    { label: 'Maintenances', paths: ['/maintenance-windows'], adminOnly: true },
    { label: 'Pages de statut', paths: ['/status-pages'], adminOnly: true },
];

const isMonitoringSection = (paths: string[]) => {
    const path = page.url.split('?')[0];

    return paths.some((href) => path === href || path.startsWith(`${href}/`));
};

const isMonitoring = computed(() => monitoringSections.some((section) => isMonitoringSection(section.paths)));

const visibleMonitoringSections = computed(() =>
    monitoringSections.filter((section) => !section.adminOnly || user.value?.isAdmin),
);

const pageTitle = computed(() => {
    if (isAdministration.value) {
        return 'Administration';
    }

    if (isMonitoring.value) {
        return 'Monitoring';
    }

    return page.url.startsWith('/docs') ? 'Documentation' : 'Sites';
});

const settingsUrl = computed(() => `/sites/${currentSite.value?.id}/edit`);

const initials = computed(() =>
    (user.value?.name ?? '')
        .split(/\s+/)
        .filter(Boolean)
        .slice(0, 2)
        .map((word) => word[0]?.toUpperCase())
        .join(''),
);

function switchSite(id: number) {
    const section =
        /^\/sites\/\d+\/(overview|realtime|pages|acquisition|audience|events|sessions|bots|cloudflare|edit)/.exec(
            page.url,
        )?.[1];

    router.visit(`/sites/${String(id)}/${section ?? 'overview'}`);
}
</script>

<template>
    <SidebarProvider>
        <Sidebar variant="inset">
            <SidebarHeader class="gap-5 px-3 pt-4">
                <div class="flex items-center gap-2 px-1">
                    <Link href="/sites" aria-label="Tous les sites"><AppLogo /></Link>
                    <span class="mt-1 text-xs text-muted-foreground tabular-nums">v{{ page.props.version }}</span>
                    <Link
                        v-if="page.props.availableVersion"
                        href="/changelog"
                        :title="`Version ${page.props.availableVersion} disponible`"
                        class="mt-1 ml-auto rounded-full bg-primary/10 px-2 py-0.5 text-xs font-medium whitespace-nowrap text-primary transition-colors hover:bg-primary/15"
                    >
                        Mise à jour
                    </Link>
                </div>

                <SiteSwitcher v-if="sites.length" :sites="sites" :current="currentSite" @select="switchSite" />
            </SidebarHeader>

            <SidebarContent>
                <SidebarGroup v-if="items.length">
                    <SidebarGroupLabel>Statistiques</SidebarGroupLabel>
                    <SidebarGroupContent>
                        <SidebarMenu class="gap-0.5">
                            <SidebarMenuItem v-for="item in items" :key="item.label">
                                <SidebarMenuButton as-child :is-active="item.active">
                                    <Link :href="item.href">
                                        <component :is="item.icon" />
                                        <span>{{ item.label }}</span>
                                    </Link>
                                </SidebarMenuButton>
                            </SidebarMenuItem>
                            <SidebarMenuItem v-if="currentSite?.canManage" class="mt-2">
                                <SidebarMenuButton as-child :is-active="page.url.startsWith(settingsUrl)">
                                    <Link :href="settingsUrl">
                                        <Settings />
                                        <span>Paramètres du site</span>
                                    </Link>
                                </SidebarMenuButton>
                            </SidebarMenuItem>
                        </SidebarMenu>
                    </SidebarGroupContent>
                </SidebarGroup>

                <SidebarGroup class="mt-auto">
                    <SidebarGroupContent>
                        <SidebarMenu class="gap-0.5">
                            <SidebarMenuItem>
                                <SidebarMenuButton as-child :is-active="page.url === '/sites'">
                                    <Link href="/sites">
                                        <Globe />
                                        <span>Tous les sites</span>
                                    </Link>
                                </SidebarMenuButton>
                            </SidebarMenuItem>
                            <SidebarMenuItem>
                                <SidebarMenuButton as-child :is-active="isMonitoring">
                                    <Link href="/monitors">
                                        <HeartPulse />
                                        <span>Monitoring</span>
                                    </Link>
                                </SidebarMenuButton>
                            </SidebarMenuItem>
                            <SidebarMenuItem>
                                <SidebarMenuButton as-child :is-active="page.url.startsWith('/docs')">
                                    <Link href="/docs">
                                        <BookOpen />
                                        <span>Documentation</span>
                                    </Link>
                                </SidebarMenuButton>
                            </SidebarMenuItem>
                            <SidebarMenuItem v-if="user?.isAdmin">
                                <SidebarMenuButton as-child :is-active="isAdministration">
                                    <Link href="/users">
                                        <ShieldCheck />
                                        <span>Administration</span>
                                    </Link>
                                </SidebarMenuButton>
                            </SidebarMenuItem>
                        </SidebarMenu>
                    </SidebarGroupContent>
                </SidebarGroup>
            </SidebarContent>

            <SidebarFooter class="px-3 pb-4">
                <div v-if="user" class="flex items-center gap-2.5 rounded-lg p-1">
                    <span
                        class="flex size-8 shrink-0 items-center justify-center rounded-full bg-primary/12 text-xs font-semibold text-primary"
                        aria-hidden="true"
                        >{{ initials }}</span
                    >
                    <div class="min-w-0 flex-1 leading-tight">
                        <p class="truncate text-sm font-medium">{{ user.name }}</p>
                        <p class="truncate text-xs text-muted-foreground">{{ user.email }}</p>
                    </div>
                    <Button
                        variant="ghost"
                        size="icon-sm"
                        :aria-label="isDark ? 'Passer en thème clair' : 'Passer en thème sombre'"
                        @click="toggleTheme"
                    >
                        <Sun v-if="isDark" />
                        <Moon v-else />
                    </Button>
                    <Button variant="ghost" size="icon-sm" as-child>
                        <Link href="/logout" method="post" as="button" aria-label="Se déconnecter">
                            <LogOut />
                        </Link>
                    </Button>
                </div>
            </SidebarFooter>
        </Sidebar>

        <SidebarInset class="bg-card md:ring-1 md:ring-border">
            <header class="flex h-14 shrink-0 items-center gap-2 border-b px-4 sm:px-6">
                <SidebarTrigger class="-ml-1" />
                <Separator orientation="vertical" class="mr-1 h-4! self-center!" />
                <template v-if="currentSite && /^\/sites\/\d+/.test(page.url)">
                    <span class="truncate text-sm font-medium">{{ currentSite.name }}</span>
                    <a
                        :href="`https://${currentSite.domain}`"
                        target="_blank"
                        rel="noopener noreferrer"
                        class="hidden items-center gap-1 truncate text-sm text-muted-foreground hover:text-foreground sm:inline-flex"
                    >
                        {{ currentSite.domain }}
                        <ExternalLink class="size-3" aria-hidden="true" />
                    </a>
                </template>
                <span v-else class="text-sm font-medium">{{ pageTitle }}</span>
            </header>

            <main class="min-w-0 flex-1 px-4 py-6 sm:px-6 lg:py-8">
                <div :class="['mx-auto space-y-6', isWide ? 'max-w-6xl' : 'max-w-4xl']">
                    <nav v-if="isAdministration" aria-label="Administration" class="-mt-2 flex gap-1 border-b">
                        <Link
                            v-for="section in administration"
                            :key="section.href"
                            :href="section.href"
                            :aria-current="isAdministrationSection(section.href) ? 'page' : undefined"
                            class="-mb-px border-b-2 border-transparent px-3 py-2 text-sm whitespace-nowrap text-muted-foreground transition-colors hover:text-foreground aria-[current=page]:border-primary aria-[current=page]:font-medium aria-[current=page]:text-foreground"
                        >
                            {{ section.label }}
                        </Link>
                    </nav>

                    <nav
                        v-if="isMonitoring && visibleMonitoringSections.length > 1"
                        aria-label="Monitoring"
                        class="-mt-2 flex gap-1 overflow-x-auto shadow-[inset_0_-1px_0_var(--border)] [scrollbar-width:none]"
                    >
                        <Link
                            v-for="section in visibleMonitoringSections"
                            :key="section.label"
                            :href="section.paths[0]"
                            :aria-current="isMonitoringSection(section.paths) ? 'page' : undefined"
                            class="border-b-2 border-transparent px-3 py-2 text-sm whitespace-nowrap text-muted-foreground transition-colors hover:text-foreground aria-[current=page]:border-primary aria-[current=page]:font-medium aria-[current=page]:text-foreground"
                        >
                            {{ section.label }}
                        </Link>
                    </nav>

                    <StatusAlert />

                    <slot />
                </div>
            </main>
        </SidebarInset>
    </SidebarProvider>
</template>
