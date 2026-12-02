import type { SiteSummary } from './types';

export interface NavigationItem {
    label: string;
    href: (site: SiteSummary) => string;
}

export const navigation: NavigationItem[] = [
    { label: "Vue d'ensemble", href: (site) => `/sites/${site.id}/overview` },
    { label: 'Temps réel', href: (site) => `/sites/${site.id}/realtime` },
    { label: 'Pages', href: (site) => `/sites/${site.id}/pages` },
    { label: 'Acquisition', href: (site) => `/sites/${site.id}/acquisition` },
    { label: 'Audience', href: (site) => `/sites/${site.id}/audience` },
    { label: 'Événements', href: (site) => `/sites/${site.id}/events` },
    { label: 'Paramètres', href: (site) => `/sites/${site.id}/edit` },
];
