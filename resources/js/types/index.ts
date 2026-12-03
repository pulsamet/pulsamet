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
}

export interface SharedProps {
    name: string;
    version: string;
    auth: { user: AuthUser | null };
    sites: SiteSummary[];
    status: string | null;
    geoipAttribution: boolean;
    [key: string]: unknown;
}

export interface SiteFormValues {
    name: string;
    domain: string;
    additionalDomains: string;
    timezone: string;
    excludedPaths: string;
    engagementEvents: string;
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
