export interface AuthUser {
    id: number;
    name: string;
    email: string;
    isAdmin: boolean;
}

export interface SiteSummary {
    id: number;
    name: string;
    domain: string;
    canManage: boolean;
    monitoring: 'up' | 'down' | null;
    /** Le site a une intégration Cloudflare, connectée ou avec des données conservées. */
    cloudflare: boolean;
}

export interface SharedProps {
    name: string;
    version: string;
    availableVersion: string | null;
    auth: { user: AuthUser | null };
    sites: SiteSummary[];
    status: string | null;
    error?: string | null;
    geoipAttribution: boolean;
    [key: string]: unknown;
}

export type SiteRole = 'manager' | 'viewer';

export interface UserRow {
    id: number;
    name: string;
    email: string;
    isAdmin: boolean;
    isCurrent: boolean;
    invitationUrl: string | null;
    sites: { id: number; name: string; role: SiteRole }[];
}

export interface UserFormValues {
    name: string;
    email: string;
    isAdmin: boolean;
    isCurrent?: boolean;
    sites: { siteId: number; role: SiteRole }[];
}

export interface SiteOption {
    id: number;
    name: string;
    domain: string;
}

export interface ChecklistItem {
    key: 'script' | 'monitor' | 'certificate' | 'domain' | 'alerts' | 'cloudflare';
    label: string;
    done: boolean;
    href: string;
    action: string;
}

export interface SiteChecklist {
    items: ChecklistItem[];
    done: number;
    total: number;
    cloudflareMonitors: string[];
}

export interface SiteFormValues {
    name: string;
    domain: string;
    additionalDomains: string;
    timezone: string;
    excludedPaths: string;
    engagementEvents: string;
}

export interface ServerKey {
    hint: string;
}

export type CloudflareStatus = 'synchronisation' | 'actif' | 'en_retard' | 'a_reconnecter' | 'deconnecte';

export interface CloudflareMetric {
    metric: 'requests' | 'bytes' | 'cache' | 'status' | 'country' | 'action';
    availability: 'available' | 'estimated' | 'unavailable';
}

export interface CloudflareState {
    connected: boolean;
    status: CloudflareStatus;
    zoneId: string;
    zoneName: string;
    plan: string | null;
    hostnames: string[];
    ignoredHosts: string[];
    excludedHosts: string[];
    credentialHint: string | null;
    lastSuccessAt: string | null;
    lastError: string | null;
    coverage: { from: string | null; until: string | null };
    historyDays: number | null;
    metrics: CloudflareMetric[];
    connectedAt: string;
}

export interface CloudflareCheck {
    zone: { id: string; name: string; plan: string | null };
    coveredHosts: string[];
    ignoredHosts: string[];
    overlappingHosts: string[];
    metrics: CloudflareMetric[];
    historyDays: number | null;
}

export interface ProcessUsage {
    process: 'server' | 'worker' | 'scheduler';
    memoryBytes: number | null;
    cpuPercent: number | null;
    recordedAt: number | null;
}

export interface AnalyticsUsage {
    memoryBytes: number;
    cpuPercent: number;
    diskBytes: number;
    events: number;
    uptimeSeconds: number;
}

export interface PostgresUsage {
    databaseBytes: number;
    pendingEvents: number;
}
