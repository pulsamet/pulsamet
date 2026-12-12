export type PeriodKey = 'today' | 'yesterday' | '7d' | '30d' | 'month' | 'last_month' | '12m' | 'custom';

export type FilterKey =
    | 'page'
    | 'source'
    | 'country'
    | 'device'
    | 'browser'
    | 'browser_version'
    | 'os'
    | 'utm_source'
    | 'utm_medium'
    | 'utm_campaign'
    | 'utm_term'
    | 'utm_content';

export interface DashboardSite {
    id: number;
    name: string;
    domain: string;
    timezone: string;
    lastEventAt: string | null;
}

export interface DashboardPeriod {
    key: PeriodKey;
    from: string;
    to: string;
    previousFrom: string;
    previousTo: string;
    interval: 'day' | 'hour';
}

export type DashboardFilters = Record<FilterKey, string | null>;

export interface Summary {
    uniqueVisitors: number;
    uniqueVisitorsIsDailySum: boolean;
    visits: number;
    pageviews: number;
    bounceRate: number;
    avgVisitDurationSeconds: number;
}

export interface SeriesPoint {
    bucket: string;
    visitors: number;
    visits: number;
    pageviews: number;
}

export interface RankedRow {
    value: string;
    visitors: number;
    visits: number;
    pageviews: number;
}

export type Metric = 'visitors' | 'visits' | 'pageviews';

export interface Unavailable {
    unavailable: true;
}

export interface OverviewStats {
    cloudflare: CloudflareOverlay | null;
    summary: { current: Summary; previous: Summary };
    timeseries: { current: SeriesPoint[]; previous: SeriesPoint[] };
    pages: RankedRow[];
    sources: RankedRow[];
    countries: RankedRow[];
    devices: RankedRow[];
}

export interface PagesStats {
    top: RankedRow[];
    entry: RankedRow[];
    exit: RankedRow[];
    withQuery: RankedRow[];
}

export interface AcquisitionStats {
    sources: RankedRow[];
    utmSources: RankedRow[];
    utmMediums: RankedRow[];
    utmCampaigns: RankedRow[];
    utmTerms: RankedRow[];
    utmContents: RankedRow[];
}

export interface AudienceStats {
    browsers: RankedRow[];
    browserVersions: RankedRow[];
    systems: RankedRow[];
    devices: RankedRow[];
    countries: RankedRow[];
    languages: RankedRow[];
}

export interface CustomEventRow {
    name: string;
    occurrences: number;
    visitors: number;
}

export interface EventPropertyRow {
    key: string;
    value: string;
    occurrences: number;
    keyOccurrences: number;
    keyValues: number;
}

export interface EventOccurrence {
    occurredAt: number;
    path: string;
    query: string;
    visitId: string;
    props: { key: string; value: string }[];
}

export interface EventsStats {
    events: CustomEventRow[];
    properties: EventPropertyRow[] | null;
    occurrences: EventOccurrence[] | null;
}

export interface BotsStats {
    hits: number;
    bots: { name: string; hits: number; pages: number; lastSeenAt: number }[];
    pages: { path: string; hits: number }[];
    addresses: { ip: string; bots: string; hits: number; lastSeenAt: number }[];
    recent: { occurredAt: number; bot: string; path: string; ip: string | null; userAgent: string | null }[];
}

export interface ActiveVisit {
    id: string;
    startedAt: number;
    lastSeenAt: number;
    entryPage: string;
    currentPage: string;
    currentQuery: string;
    source: string;
    country: string;
    device: string;
    browser: string;
    pageviews: number;
}

export interface RealtimeRank {
    value: string;
    visitors: number;
}

export interface RealtimeMinute {
    minute: number;
    pageviews: number;
    visitors: number;
    previousPageviews: number;
}

export interface RealtimeEvent {
    occurredAt: number;
    kind: 'pageview' | 'custom';
    name: string;
    path: string;
    query: string;
    referrerDomain: string;
    country: string;
    device: string;
    browser: string;
    visitId: string;
    fromServer: boolean;
}

export interface RealtimeStats {
    updatedAt: number;
    activeVisitors: number;
    visitors: ActiveVisit[];
    topPages: RealtimeRank[];
    topSources: RealtimeRank[];
    topCountries: RealtimeRank[];
    perMinute: RealtimeMinute[];
    recentEvents: RealtimeEvent[];
}

export interface VisitSummary {
    id: string;
    visitor: string;
    startedAt: number;
    durationSeconds: number;
    pageviews: number;
    customEvents: number;
    entryPage: string;
    exitPage: string;
    source: string;
    utmCampaign: string;
    country: string;
    device: string;
    browser: string;
    os: string;
}

export interface VisitsStats {
    visits: VisitSummary[];
    offset: number;
    perPage: number;
    hasMore: boolean;
    includeInstant: boolean;
    instantCount: number;
}

export interface JourneyEvent {
    occurredAt: number;
    kind: 'pageview' | 'custom';
    name: string;
    path: string;
    query: string;
    props: { key: string; value: string }[];
}

export interface Journey {
    visit: VisitSummary;
    events: JourneyEvent[];
    sameDayVisits: VisitSummary[];
}

export interface DownMonitor {
    id: string;
    name: string;
    since: string | null;
}

/** Heures locales du site, sans décalage, comme les créneaux de la courbe. */
export interface Outage {
    monitorId: string;
    monitorName: string;
    startedAt: string;
    endedAt: string | null;
}

/** Occurrence d'une fenêtre de maintenance, en heures locales du site. */
export interface Maintenance {
    title: string;
    startedAt: string;
    endedAt: string | null;
}

export interface CloudflareOverlay {
    /** Créneaux où Cloudflare a servi un nombre anormal de réponses 5xx aux visiteurs. */
    errors: { bucket: string; count: number }[];
    /** `ratio` plafonné à 1 ; `since` : premier jour comparé quand l'historique Cloudflare ne couvre pas toute la période. */
    coverage: { ratio: number; since: string | null } | null;
}

export interface CloudflareKpi {
    /** `null` : aucune donnée sur la période, ce qui est différent de zéro. */
    value: number | null;
    /** `null` : période précédente non couverte par l'historique importé. */
    previous: number | null;
}

export interface CloudflareRow {
    value: string;
    requests: number;
}

export interface CloudflareStats {
    empty: boolean;
    kpis: {
        requests: CloudflareKpi;
        visits: CloudflareKpi;
        bytes: CloudflareKpi;
        blocked: CloudflareKpi;
        cache: { hits: number | null; known: number | null; rate: number | null; previousRate: number | null };
    };
    estimated: Record<'cache' | 'status' | 'country' | 'action', boolean>;
    /** Visites de Pulsamet sur la même période, `null` si indisponibles. */
    pulsametVisits: number | null;
    series: { bucket: string; requests: number | null; visits: number | null }[];
    cache: CloudflareRow[];
    classes: CloudflareRow[];
    codes: CloudflareRow[];
    countries: CloudflareRow[];
    actions: CloudflareRow[];
}
