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
