import { http } from '@inertiajs/vue3';
import { formatDuration, formatNumber, formatPercent } from '@/lib/format';
import type { AnnouncementKind, DisplayState, MonitorType, StatusOverall } from '@/types/monitoring';

export const stateMeta: Record<DisplayState, { label: string; dot: string; text: string }> = {
    up: { label: 'Opérationnel', dot: 'bg-success', text: 'text-success' },
    down: { label: 'En panne', dot: 'bg-destructive', text: 'text-destructive' },
    suspect: { label: 'Suspect', dot: 'bg-chart-3', text: 'text-chart-3' },
    unknown: { label: 'Inconnu', dot: 'bg-muted-foreground', text: 'text-muted-foreground' },
    paused: { label: 'En pause', dot: 'bg-muted-foreground', text: 'text-muted-foreground' },
    maintenance: { label: 'Maintenance', dot: 'bg-chart-5', text: 'text-chart-5' },
};

export const typeLabels: Record<MonitorType, string> = { http: 'HTTP', tcp: 'TCP', icmp: 'Ping', dns: 'DNS' };

export const announcementKinds: Record<AnnouncementKind, string> = {
    info: 'Information',
    maintenance: 'Maintenance',
    incident: 'Incident',
    resolved: 'Résolu',
};

export const announcementTones: Record<AnnouncementKind, { badge: string; accent: string }> = {
    info: { badge: 'border-primary/40 bg-primary/10 text-primary', accent: 'border-l-primary' },
    maintenance: { badge: 'border-chart-5/40 bg-chart-5/10 text-chart-5', accent: 'border-l-chart-5' },
    incident: { badge: 'border-destructive/40 bg-destructive/10 text-destructive', accent: 'border-l-destructive' },
    resolved: { badge: 'border-success/40 bg-success/10 text-success', accent: 'border-l-success' },
};

export const overallMeta: Record<StatusOverall, { label: string; banner: string }> = {
    operational: {
        label: 'Tous les systèmes sont opérationnels',
        banner: 'border-success/40 bg-success/10 text-success',
    },
    degraded: { label: 'Performances dégradées', banner: 'border-chart-3/40 bg-chart-3/10 text-chart-3' },
    partial_outage: { label: 'Panne partielle', banner: 'border-chart-3/40 bg-chart-3/10 text-chart-3' },
    major_outage: { label: 'Panne majeure', banner: 'border-destructive/40 bg-destructive/10 text-destructive' },
    maintenance: { label: 'Maintenance en cours', banner: 'border-chart-5/40 bg-chart-5/10 text-chart-5' },
    unknown: { label: 'État inconnu', banner: 'border-border bg-muted text-muted-foreground' },
};

export const insufficientData = 'Données insuffisantes';

export function formatAvailability(value: number | null): string {
    return value === null ? insufficientData : formatPercent(value);
}

export function formatLatency(value: number | null): string {
    return value === null ? '-' : `${formatNumber(Math.round(value))} ms`;
}

export function formatLongDuration(milliseconds: number | null): string {
    if (milliseconds === null) {
        return '-';
    }

    return milliseconds < 1000 ? `${formatNumber(Math.round(milliseconds))} ms` : formatDuration(milliseconds / 1000);
}

export function formatInstant(value: string | number | null, timeZone?: string): string {
    if (value === null) {
        return '-';
    }

    return new Date(value).toLocaleString('fr-FR', { dateStyle: 'medium', timeStyle: 'medium', timeZone });
}

export function formatInterval(seconds: number): string {
    return seconds < 60 ? `${seconds} s` : `${seconds / 60} min`;
}

export interface MonitorTestResult {
    id: number;
    status: 'pending' | 'running' | 'done' | 'skipped';
    outcome: 'up' | 'down' | 'unknown' | null;
    latencyMs: number | null;
    statusCode: number | null;
    error: string | null;
    detail: string | null;
    finishedAt: string | number | null;
}

export class RateLimitedError extends Error {}

async function requestJson<T>(method: 'get' | 'post', url: string): Promise<T> {
    try {
        const response = await http.getClient().request({
            method,
            url,
            headers: { Accept: 'application/json', 'X-Requested-With': 'XMLHttpRequest' },
        });

        return JSON.parse(response.data) as T;
    } catch (error) {
        if ((error as { response?: { status: number } }).response?.status === 429) {
            throw new RateLimitedError();
        }

        throw error;
    }
}

export function fetchJson<T>(url: string): Promise<T> {
    return requestJson<T>('get', url);
}

export async function runManualTest(
    monitorId: number,
    onUpdate: (result: MonitorTestResult) => void,
    isCancelled: () => boolean,
): Promise<void> {
    const { id } = await requestJson<{ id: number }>('post', `/monitors/${monitorId}/tests`);
    const deadline = Date.now() + 70_000;

    while (Date.now() < deadline && !isCancelled()) {
        await new Promise((resolve) => setTimeout(resolve, 1000));

        const result = await requestJson<MonitorTestResult>('get', `/monitors/${monitorId}/tests/${id}`);
        onUpdate(result);

        if (result.status === 'done' || result.status === 'skipped') {
            return;
        }
    }

    if (!isCancelled()) {
        throw new Error('timeout');
    }
}

export const importStatusMeta: Record<string, { label: string; class: string }> = {
    analysed: { label: 'Analysé', class: 'text-chart-3' },
    importing: { label: 'Import en cours', class: 'text-chart-3' },
    imported: { label: 'Importé', class: 'text-success' },
    failed: { label: 'Échec', class: 'text-destructive' },
    rolled_back: { label: 'Annulé', class: 'text-muted-foreground' },
    expired: { label: 'Expiré', class: 'text-muted-foreground' },
};
