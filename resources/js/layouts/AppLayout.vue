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
import { ExternalLink, Gauge, Globe, LogOut, Moon, Settings, Sun, Users } from '@lucide/vue';
import { computed } from 'vue';

const page = usePage<SharedProps>();
const { isDark, toggle: toggleTheme } = useTheme();

const sites = computed(() => page.props.sites);
const user = computed(() => page.props.auth.user);
const isDashboard = computed(() => page.component.startsWith('Dashboard/'));

const currentSite = computed(() => {
    const id = Number(/^\/sites\/(\d+)/.exec(page.url)?.[1]);

    return sites.value.find((site) => site.id === id) ?? sites.value[0];
});

const items = computed(() =>
    currentSite.value
        ? navigation.map((item) => {
              const href = item.href(currentSite.value!);

              return { label: item.label, icon: item.icon, href, active: page.url.startsWith(href) };
          })
        : [],
);

const pageTitle = computed(() => {
    if (page.url.startsWith('/usage')) {
        return 'Ressources';
    }

    return page.url.startsWith('/users') ? 'Utilisateurs' : 'Sites';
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
    const section = /^\/sites\/\d+\/(overview|realtime|pages|acquisition|audience|events|sessions|edit)/.exec(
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
                            <SidebarMenuItem v-if="currentSite?.canManage">
                                <SidebarMenuButton as-child :is-active="page.url.startsWith(settingsUrl)">
                                    <Link :href="settingsUrl">
                                        <Settings />
                                        <span>Paramètres</span>
                                    </Link>
                                </SidebarMenuButton>
                            </SidebarMenuItem>
                            <SidebarMenuItem v-if="user?.isAdmin">
                                <SidebarMenuButton as-child :is-active="page.url.startsWith('/users')">
                                    <Link href="/users">
                                        <Users />
                                        <span>Utilisateurs</span>
                                    </Link>
                                </SidebarMenuButton>
                            </SidebarMenuItem>
                            <SidebarMenuItem v-if="user?.isAdmin">
                                <SidebarMenuButton as-child :is-active="page.url.startsWith('/usage')">
                                    <Link href="/usage">
                                        <Gauge />
                                        <span>Ressources</span>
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
                <Separator orientation="vertical" class="mr-1 h-4!" />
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
                <div :class="['mx-auto space-y-6', isDashboard ? 'max-w-6xl' : 'max-w-4xl']">
                    <StatusAlert />

                    <slot />
                </div>
            </main>
        </SidebarInset>
    </SidebarProvider>
</template>
