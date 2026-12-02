import type { SiteSummary } from './types';

export interface NavigationItem {
    label: string;
    /** Absent while the page does not exist yet: the entry is shown disabled. */
    href?: (site: SiteSummary) => string;
}

export const navigation: NavigationItem[] = [
    { label: "Vue d'ensemble" },
    { label: 'Temps réel' },
    { label: 'Pages' },
    { label: 'Acquisition' },
    { label: 'Audience' },
    { label: 'Événements' },
    { label: 'Paramètres', href: (site) => `/sites/${site.id}/edit` },
];
