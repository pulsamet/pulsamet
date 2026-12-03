export interface AuthUser {
    id: number;
    name: string;
    email: string;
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
