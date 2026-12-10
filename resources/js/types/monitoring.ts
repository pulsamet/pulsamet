export type MonitorType = 'http' | 'tcp' | 'icmp' | 'dns' | 'heartbeat';

export type DisplayState = 'up' | 'down' | 'suspect' | 'unknown' | 'paused' | 'maintenance';

export interface MonitorSummary {
    id: number;
    name: string;
    type: MonitorType;
    siteId: number | null;
    target: string;
    method: string | null;
    state: string;
    displayState: DisplayState;
    enabled: boolean;
    availability24h: number | null;
    availability30d: number | null;
    days: MonitorDay[];
    lastLatencyMs: number | null;
    lastError: string | null;
    lastCheckAt: string | null;
    lastHeartbeatAt: string | null;
    nextCheckAt: string | null;
    pausedUntil: string | null;
    intervalSeconds: number;
    timeoutSeconds: number;
    maxRetries: number;
    importBatchId: string | null;
    createdAt: string;
}

export type CheckKind = 'periodic' | 'retry' | 'manual';

export interface MonitorCheck {
    id: number;
    scheduledAt: number | null;
    checkedAt: number;
    kind: CheckKind;
    outcome: string;
    statusCode: number | null;
    latencyMs: number | null;
    totalDurationMs: number | null;
    error: string | null;
    errorCategory: string | null;
    detail: string | null;
    dnsRecords: string[] | null;
    inMaintenance: boolean;
    origin: 'native' | 'imported';
}

export interface MonitorIncident {
    id: number;
    firstFailureAt: number;
    confirmedAt: number | null;
    endedAt: number | null;
    endReason: string | null;
    error: string | null;
    statusCode: number | null;
    detail: string | null;
    attempts: number;
    durationMs: number | null;
    imported: boolean;
}

export interface MonitorStats {
    availability: number | null;
    availability_outside_maintenance: number | null;
    observed_checks: number;
    valid_checks: number;
    expected_checks: number;
    coverage: number | null;
    latency: {
        count: number;
        average_ms: number;
        min_ms: number;
        max_ms: number;
        p50_ms: number;
        p95_ms: number;
        p99_ms: number;
    } | null;
    downtime_ms: number;
    downtime_outside_maintenance_ms: number;
    incidents: number;
}

export interface MonitorDay {
    day: string;
    up: number;
    down: number;
    unknown: number;
    availability: number | null;
    status: 'up' | 'down' | 'partial' | 'unknown';
}

export interface LatencyPoint {
    at: number;
    latency_ms: number | null;
    up: boolean;
    down: boolean;
}

export interface RealUserLatencyPoint {
    at: number;
    p50: number;
    p95: number;
    requests: number;
}

export interface MonitorCertificate {
    state: 'valid' | 'expiring' | 'expired' | 'invalid';
    expiresAt: string | null;
    checkedAt: string | null;
}

export interface MonitorDomain {
    domain: string;
    state: string;
    expiresAt: string | null;
    source: string | null;
    checkedAt: string | null;
    lastReliableAt: string | null;
    error: string | null;
}

export interface MonitorNotification {
    id: number;
    event: string;
    channel: string;
    status: 'pending' | 'sent' | 'failed' | 'cancelled';
    attempts: number;
    error: string | null;
    sentAt: string | null;
    createdAt: string;
}

export type ImpactEstimate =
    | {
          status: 'available';
          expected: number;
          observed: number;
          lost: number;
          lost_low: number;
          lost_high: number;
          slots: number;
          comparables: number;
      }
    | { status: 'unavailable'; reason: string };

export interface MonitorImpact {
    estimate: ImpactEstimate;
    period?: { from: string; to: string };
    reference?: { from: string; to: string; weeks: number };
    mergedIncidents?: boolean;
    slotMinutes?: number;
    notice: string;
}

export interface CloudflareImpactSeries {
    values: (number | null)[];
    /** Moyenne des mêmes créneaux des semaines précédentes, `null` sans historique suffisant. */
    reference: (number | null)[] | null;
}

export type CloudflareImpact =
    | { unavailable: true }
    | { available: false; reason: string }
    | {
          available: true;
          slotMinutes: number;
          referenceWeeks: number;
          slots: number[];
          series: Record<'requests' | 'visits' | 'errors5xx' | 'errors52x' | 'blocked', CloudflareImpactSeries>;
          during: Record<'requests' | 'visits' | 'errors5xx' | 'errors52x' | 'blocked', number | null>;
          facts: string[];
          notice: string;
      };

export interface MonitorHeaderField {
    name: string;
    value: string | null;
    sensitive: boolean;
    has_secret?: boolean;
}

export interface MonitorAssertion {
    path: string;
    operator: string;
    value: string | null;
}

export interface MonitorFormValues {
    id?: number;
    name: string;
    site_id: number | null;
    type: MonitorType;
    url: string;
    method: string;
    headers: MonitorHeaderField[];
    body: string;
    auth_mode: 'none' | 'basic' | 'bearer' | 'api_key' | 'custom';
    auth_username: string;
    auth_header: string;
    has_auth_secret: boolean;
    expected_status: string;
    content_match_mode: 'present' | 'absent' | null;
    content_match_text: string;
    assertions: MonitorAssertion[];
    max_redirects: number;
    host: string;
    port: number | null;
    dns_name: string;
    dns_record_type: string;
    dns_expected: string;
    dns_resolver: string;
    interval_seconds: number;
    timeout_seconds: number;
    max_retries: number;
    retry_interval_seconds: number;
    slow_threshold_ms: number | null;
    heartbeat_grace_minutes: number;
    domain_check_enabled: boolean;
    domain_thresholds: string;
    channel_ids: number[];
    enabled: boolean;
}

export interface MonitorFormOptions {
    sites: { id: number; name: string; domain: string }[];
    allowSiteless: boolean;
    channels: { id: number; name: string; type: string; enabled: boolean }[];
    intervals: number[];
    heartbeatIntervals: number[];
    customResolvers: boolean;
}

export type ChannelType =
    | 'email'
    | 'discord'
    | 'telegram'
    | 'slack'
    | 'webhook'
    | 'ntfy'
    | 'gotify'
    | 'teams'
    | 'pushover';

export interface MonitorChannel {
    id: number;
    name: string;
    type: ChannelType;
    typeLabel: string;
    hint: string;
    enabled: boolean;
    isDefault: boolean;
    weeklyDigest: boolean;
    hasSigningSecret: boolean;
    importBatchId: string | null;
    createdAt: string | number;
}

export type MaintenanceKind = 'once' | 'weekly';

export interface MaintenanceWindow {
    id: number;
    title: string;
    reason: string;
    kind: MaintenanceKind;
    timezone: string;
    starts_at: string | null;
    ends_at: string | null;
    weekdays: number[];
    start_time: string | null;
    end_time: string | null;
    active: boolean;
    monitor_ids: string[];
    inProgress: boolean;
    nextStart: string | null;
}

export interface MaintenanceMonitorOption {
    id: string;
    name: string;
    target: string;
    siteId: number | null;
}

export type StatusOverall = 'operational' | 'degraded' | 'partial_outage' | 'major_outage' | 'maintenance' | 'unknown';

export type AnnouncementKind = 'info' | 'maintenance' | 'incident' | 'resolved';

export interface StatusPageSummary {
    slug: string;
    title: string;
    published: boolean;
    url: string;
    importBatchId: string | null;
}

export interface StatusPageMonitor {
    monitor_id: string;
    group_name: string;
    display_name: string;
}

export interface StatusPageFormValues {
    id?: number;
    slug: string;
    title: string;
    description: string;
    logo_url: string;
    published: boolean;
    url?: string;
    monitors: StatusPageMonitor[];
}

export interface StatusAnnouncementRow {
    id: number;
    title: string;
    body: string;
    kind: AnnouncementKind;
    publishedAt: string | number;
    endedAt: string | number | null;
}

export interface PublicStatusDay {
    day: string;
    up: number;
    down: number;
    unknown: number;
    availability: number | null;
    status: 'up' | 'down' | 'partial' | 'unknown';
}

export interface PublicStatusService {
    name: string;
    state: DisplayState;
    availability30d: number | null;
    days: PublicStatusDay[];
}

export interface PublicStatus {
    title: string;
    description: string | null;
    logoUrl: string | null;
    overall: StatusOverall;
    groups: { name: string; services: PublicStatusService[] }[];
    incidents: { service: string; startedAt: string | number; endedAt: string | number | null }[];
    maintenances: {
        title: string;
        service: string;
        startsAt: string | number;
        endsAt: string | number;
        inProgress: boolean;
    }[];
    announcements: { title: string; body: string; kind: AnnouncementKind; publishedAt: string | number }[];
    generatedAt: string | number;
}

export type ImportStatus = 'analysed' | 'importing' | 'imported' | 'failed' | 'rolled_back' | 'expired';

export interface ImportBatch {
    id: string;
    fileName: string;
    format: string;
    sourceVersion: string | null;
    status: ImportStatus;
    error: string | null;
    author: string | null;
    createdAt: number;
    importedAt: number | null;
    rolledBackAt: number | null;
}

export interface ImportPreviewItem {
    sourceId: number;
    name: string;
    kumaType?: string;
    kind?: string;
    compatible: boolean;
    reasons: string[];
    warnings: string[];
    secretsToReconfigure: string[];
    alreadyImported: boolean;
}

export interface ImportPreview {
    monitors: ImportPreviewItem[];
    channels: ImportPreviewItem[];
    maintenances: ImportPreviewItem[];
    statusPages: ImportPreviewItem[];
    groups: { source_id: number; name: string }[];
    heartbeats: { count: number; truncated: boolean };
}

export interface ImportResult {
    kind: string;
    name: string;
    status: 'created' | 'skipped' | 'failed' | 'deleted' | 'rolled_back';
    message: string | null;
}
