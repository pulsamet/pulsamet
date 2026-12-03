<script setup lang="ts">
import AppLogo from '@/components/AppLogo.vue';
import StatusAlert from '@/components/StatusAlert.vue';
import { NativeSelect, NativeSelectOption } from '@/components/ui/native-select';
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
import { Globe, LogOut } from '@lucide/vue';
import { computed } from 'vue';

const page = usePage<SharedProps>();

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

function switchSite(id: unknown) {
    const section = /^\/sites\/\d+\/(overview|realtime|pages|acquisition|audience|events|edit)/.exec(page.url)?.[1];

    router.visit(`/sites/${String(id)}/${section ?? 'overview'}`);
}
</script>

<template>
    <SidebarProvider>
        <Sidebar>
            <SidebarHeader class="gap-4 p-4">
                <Link href="/sites"><AppLogo /></Link>

                <div v-if="sites.length" class="space-y-1.5">
                    <label for="site-switcher" class="text-xs font-medium text-muted-foreground">Site</label>
                    <NativeSelect
                        id="site-switcher"
                        class="w-full"
                        :model-value="currentSite?.id"
                        @update:model-value="switchSite"
                    >
                        <NativeSelectOption v-for="site in sites" :key="site.id" :value="site.id">
                            {{ site.name }}
                        </NativeSelectOption>
                    </NativeSelect>
                </div>
            </SidebarHeader>

            <SidebarContent>
                <SidebarGroup v-if="items.length">
                    <SidebarGroupLabel>Statistiques</SidebarGroupLabel>
                    <SidebarGroupContent>
                        <SidebarMenu>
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

                <SidebarGroup>
                    <SidebarGroupContent>
                        <SidebarMenu>
                            <SidebarMenuItem>
                                <SidebarMenuButton as-child :is-active="page.url === '/sites'">
                                    <Link href="/sites">
                                        <Globe />
                                        <span>Tous les sites</span>
                                    </Link>
                                </SidebarMenuButton>
                            </SidebarMenuItem>
                        </SidebarMenu>
                    </SidebarGroupContent>
                </SidebarGroup>
            </SidebarContent>

            <SidebarFooter class="gap-3 p-4">
                <div v-if="user" class="min-w-0">
                    <p class="truncate text-sm font-medium">{{ user.name }}</p>
                    <p class="truncate text-xs text-muted-foreground">{{ user.email }}</p>
                </div>
                <SidebarMenu>
                    <SidebarMenuItem>
                        <SidebarMenuButton as-child>
                            <Link href="/logout" method="post" as="button">
                                <LogOut />
                                <span>Se déconnecter</span>
                            </Link>
                        </SidebarMenuButton>
                    </SidebarMenuItem>
                </SidebarMenu>
                <p v-if="page.props.geoipAttribution" class="text-xs text-muted-foreground">
                    Géolocalisation IP par
                    <a
                        href="https://db-ip.com"
                        class="underline transition hover:text-foreground"
                        target="_blank"
                        rel="noopener noreferrer"
                        >DB-IP</a
                    >
                </p>
            </SidebarFooter>
        </Sidebar>

        <SidebarInset>
            <header class="flex h-12 items-center gap-2 border-b px-4 md:hidden">
                <SidebarTrigger />
                <AppLogo />
            </header>

            <main class="min-w-0 flex-1 px-4 py-8 sm:px-8">
                <div :class="['mx-auto space-y-6', isDashboard ? 'max-w-6xl' : 'max-w-4xl']">
                    <StatusAlert />

                    <slot />
                </div>
            </main>
        </SidebarInset>
    </SidebarProvider>
</template>
