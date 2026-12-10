import { Activity, Bot, Cloud, FileText, LayoutDashboard, Route, Share2, Users, Zap } from '@lucide/vue';
import type { Component } from 'vue';
import type { SiteSummary } from './types';

export interface NavigationItem {
    label: string;
    icon: Component;
    href: (site: SiteSummary) => string;
    visible?: (site: SiteSummary) => boolean;
}

export const navigation: NavigationItem[] = [
    { label: "Vue d'ensemble", icon: LayoutDashboard, href: (site) => `/sites/${site.id}/overview` },
    { label: 'Temps réel', icon: Activity, href: (site) => `/sites/${site.id}/realtime` },
    { label: 'Pages', icon: FileText, href: (site) => `/sites/${site.id}/pages` },
    { label: 'Acquisition', icon: Share2, href: (site) => `/sites/${site.id}/acquisition` },
    { label: 'Audience', icon: Users, href: (site) => `/sites/${site.id}/audience` },
    { label: 'Événements', icon: Zap, href: (site) => `/sites/${site.id}/events` },
    { label: 'Sessions', icon: Route, href: (site) => `/sites/${site.id}/sessions` },
    { label: 'Bots', icon: Bot, href: (site) => `/sites/${site.id}/bots` },
    {
        label: 'Cloudflare',
        icon: Cloud,
        href: (site) => `/sites/${site.id}/cloudflare`,
        visible: (site) => site.cloudflare,
    },
];
