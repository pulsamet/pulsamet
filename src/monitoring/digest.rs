//! Rapport hebdomadaire par site (visites, disponibilité, Cloudflare), envoyé aux canaux e-mail et
//! Discord qui l'ont demandé, pour les moniteurs rattachés à chaque canal.

use std::collections::{HashMap, HashSet};

use laravel::mail;
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use pulsamet_analytics::query::{self, Dimension, Filters, PageList, Range, Scope};
use pulsamet_monitoring::stats::{self, Interval};
use pulsamet_monitoring::store;

use crate::cloudflare::stats as cloudflare;
use crate::http::dashboard::to_time_date;
use crate::mail::{DigestSection, MonitoringDigest};
use crate::models::{
    ChannelType, Monitor, MonitorDomainState, MonitorIncident, MonitorTlsState, NotificationChannel, Site,
};
use crate::monitoring::notifications::{self, observed_duration};
use crate::monitoring::{discord, from_millis, impact, millis, now, to_offset};
use crate::services::clickhouse::Clickhouse;

const PERIOD_DAYS: i64 = 7;
const UPCOMING_DAYS: i64 = 30;
const MAX_IMPACT_INCIDENTS: usize = 10;
const MONTHS: [&str; 12] = [
    "janvier",
    "février",
    "mars",
    "avril",
    "mai",
    "juin",
    "juillet",
    "août",
    "septembre",
    "octobre",
    "novembre",
    "décembre",
];

/// Tâche planifiée : envoie le rapport des sept derniers jours aux canaux abonnés.
pub async fn send_weekly(clickhouse: Inject<Clickhouse>) -> laravel::Result<()> {
    send(&clickhouse).await
}

pub async fn send(clickhouse: &Clickhouse) -> laravel::Result<()> {
    let channels: Vec<NotificationChannel> = NotificationChannel::query()
        .filter(NotificationChannel::enabled.eq(true))
        .filter(NotificationChannel::weekly_digest.eq(true))
        .get()
        .await?;
    if channels.is_empty() {
        return Ok(());
    }

    let monitors: Vec<Monitor> = Monitor::query()
        .filter(Monitor::enabled.eq(true))
        .order_by(Monitor::name)
        .get()
        .await?;
    if monitors.is_empty() {
        return Ok(());
    }

    let report = Report::load(clickhouse, &monitors).await?;
    let url = format!("{}/monitors", laravel::config().app.url.trim_end_matches('/'));
    let everything: Vec<&Monitor> = monitors.iter().collect();
    let digest = report.digest(&everything, url).await?;
    for channel in channels {
        match channel.kind {
            ChannelType::Email => {
                for recipient in &channel.settings.recipients {
                    mail::to(recipient.as_str())
                        .send(MonitoringDigest {
                            title: format!("Pulsamet - Rapport hebdomadaire {}", digest.period),
                            headline: digest.headline.clone(),
                            sections: digest.sections(),
                            url: digest.url.clone(),
                        })
                        .await?;
                }
            }
            ChannelType::Discord => {
                let body = discord::digest(&digest, now());
                if let Err(error) = notifications::send_discord(&channel.settings, body).await {
                    tracing::warn!(channel = channel.id, %error, "monitoring digest not delivered");
                }
            }
            _ => {}
        }
    }

    Ok(())
}

pub struct Digest {
    /// Semaine couverte, par exemple « du 3 au 9 décembre ».
    pub period: String,
    pub headline: String,
    pub sites: Vec<SiteReport>,
    /// Moniteurs qui ne sont rattachés à aucun site.
    pub others: Vec<Week>,
    /// Certificats et noms de domaine à renouveler, du plus proche au plus lointain.
    pub upcoming: Vec<String>,
    pub url: String,
}

pub struct SiteReport {
    pub name: String,
    pub domain: String,
    pub monitors: Vec<Week>,
    pub visits: Option<Visits>,
    /// Visites estimées perdues pendant les incidents de la semaine.
    pub lost_visits: Option<u64>,
    pub cloudflare: Option<CloudflareWeek>,
}

#[derive(Clone)]
pub struct Week {
    pub name: String,
    pub availability: Option<f64>,
    pub latency_ms: Option<f64>,
    pub incidents: usize,
    pub downtime_ms: i64,
}

#[derive(Clone)]
pub struct Visits {
    pub current: u64,
    pub previous: u64,
    pub pages: Vec<(String, u64)>,
    pub source: Option<(String, u64)>,
}

#[derive(Clone)]
pub struct CloudflareWeek {
    pub requests: Option<u64>,
    pub visits: Option<u64>,
    pub cache_rate: Option<f64>,
    pub blocked: Option<u64>,
    pub server_errors: Option<u64>,
}

#[derive(Clone, Default)]
struct SiteData {
    visits: Option<Visits>,
    lost_visits: Option<u64>,
    cloudflare: Option<CloudflareWeek>,
}

impl Digest {
    pub fn incidents(&self) -> usize {
        self.sites
            .iter()
            .flat_map(|site| &site.monitors)
            .chain(&self.others)
            .map(|week| week.incidents)
            .sum()
    }

    fn sections(&self) -> Vec<DigestSection> {
        let mut sections: Vec<DigestSection> = self.sites.iter().map(SiteReport::section).collect();
        if !self.others.is_empty() {
            sections.push(DigestSection {
                title: "Autres moniteurs".to_owned(),
                lines: self.others.iter().map(monitor_line).collect(),
            });
        }
        if !self.upcoming.is_empty() {
            sections.push(DigestSection {
                title: "À renouveler dans les 30 prochains jours".to_owned(),
                lines: self.upcoming.clone(),
            });
        }

        sections
    }
}

impl SiteReport {
    fn section(&self) -> DigestSection {
        let mut lines = Vec::new();
        if let Some(visits) = &self.visits {
            lines.push(format!("Visites : {}.", visits.summary()));
            if let Some(pages) = visits.pages_line() {
                lines.push(format!("Pages les plus vues : {pages}."));
            }
            if let Some(source) = visits.source_line() {
                lines.push(format!("Première source : {source}."));
            }
        }
        lines.extend(self.monitors.iter().map(monitor_line));
        if let Some(lost) = self.lost_visits {
            lines.push(lost_visits_line(lost));
        }
        if let Some(text) = self.cloudflare.as_ref().and_then(CloudflareWeek::summary) {
            lines.push(format!("Cloudflare : {text}."));
        }

        DigestSection {
            title: format!("{} ({})", self.name, self.domain),
            lines,
        }
    }
}

impl Visits {
    pub fn summary(&self) -> String {
        let total = format!("{} {}", count(self.current), plural(self.current, "visite", "visites"));
        match self.change() {
            Some(change) => format!("{total} ({change} par rapport à la semaine précédente)"),
            None => total,
        }
    }

    pub fn pages_line(&self) -> Option<String> {
        (!self.pages.is_empty()).then(|| {
            self.pages
                .iter()
                .map(|(path, views)| format!("{path} ({} {})", count(*views), plural(*views, "vue", "vues")))
                .collect::<Vec<_>>()
                .join(", ")
        })
    }

    pub fn source_line(&self) -> Option<String> {
        self.source
            .as_ref()
            .map(|(source, visits)| format!("{source} ({} {})", count(*visits), plural(*visits, "visite", "visites")))
    }

    fn change(&self) -> Option<String> {
        if self.previous == 0 {
            return None;
        }
        let change = ((self.current as f64 - self.previous as f64) * 100.0 / self.previous as f64).round();

        Some(if change == 0.0 {
            "stable".to_owned()
        } else {
            format!("{change:+} %")
        })
    }
}

impl CloudflareWeek {
    pub fn summary(&self) -> Option<String> {
        let parts: Vec<String> = [
            self.requests
                .map(|value| format!("{} {}", count(value), plural(value, "requête", "requêtes"))),
            self.visits
                .map(|value| format!("{} {}", count(value), plural(value, "visite", "visites"))),
            self.cache_rate
                .map(|rate| format!("{} % servies par le cache", percent(rate * 100.0))),
            self.blocked.map(|value| {
                format!(
                    "{} {}",
                    count(value),
                    plural(value, "événement bloqué", "événements bloqués")
                )
            }),
            self.server_errors
                .map(|value| format!("{} {}", count(value), plural(value, "erreur 5xx", "erreurs 5xx"))),
        ]
        .into_iter()
        .flatten()
        .collect();

        (!parts.is_empty()).then(|| parts.join(" - "))
    }
}

/// Données de la semaine, calculées une fois pour tous les canaux.
struct Report {
    window: Interval,
    period: String,
    weeks: HashMap<Uuid, Week>,
    sites: HashMap<i64, Site>,
    data: HashMap<i64, SiteData>,
}

impl Report {
    async fn load(clickhouse: &Clickhouse, monitors: &[Monitor]) -> laravel::Result<Self> {
        let to = now();
        let from = to - (PERIOD_DAYS * 24).hours();
        let window = Interval::new(millis(from), millis(to));
        let ids: Vec<Uuid> = monitors.iter().map(|monitor| monitor.id).collect();
        let counts = store::counts_by_monitor(clickhouse.client(), &ids, to_offset(from), to_offset(to)).await?;
        let latencies =
            store::average_latency_by_monitor(clickhouse.client(), &ids, to_offset(from), to_offset(to)).await?;
        let incidents = incidents(&ids, window).await?;

        let weeks = monitors
            .iter()
            .map(|monitor| {
                let (incident_count, downtime_ms) = incidents.get(&monitor.id).copied().unwrap_or_default();
                let monitor_counts = counts
                    .iter()
                    .find(|row| row.monitor_id == monitor.id && row.monitor_type == monitor.kind.as_str());
                let week = Week {
                    name: monitor.name.clone(),
                    availability: monitor_counts.and_then(|row| stats::availability(row.up, row.valid)),
                    latency_ms: latencies
                        .iter()
                        .find(|row| row.monitor_id == monitor.id && row.monitor_type == monitor.kind.as_str())
                        .map(|row| row.average_ms),
                    incidents: incident_count,
                    downtime_ms,
                };

                (monitor.id, week)
            })
            .collect();

        let site_ids: Vec<i64> = monitors.iter().filter_map(|monitor| monitor.site_id).collect();
        let sites: HashMap<i64, Site> = Site::query()
            .filter(Site::id.is_in(site_ids))
            .get()
            .await?
            .into_iter()
            .map(|site| (site.id, site))
            .collect();
        let mut data = HashMap::new();
        for site in sites.values() {
            let site_monitors: Vec<&Monitor> = monitors
                .iter()
                .filter(|monitor| monitor.site_id == Some(site.id))
                .collect();
            data.insert(site.id, site_data(clickhouse, site, &site_monitors, window).await);
        }

        Ok(Self {
            window,
            period: period_label(),
            weeks,
            sites,
            data,
        })
    }

    async fn digest(&self, monitors: &[&Monitor], url: String) -> laravel::Result<Digest> {
        let mut by_site: Vec<(&Site, Vec<Week>)> = Vec::new();
        let mut others = Vec::new();
        for monitor in monitors {
            let Some(week) = self.weeks.get(&monitor.id).cloned() else {
                continue;
            };
            match monitor.site_id.and_then(|id| self.sites.get(&id)) {
                Some(site) => match by_site.iter_mut().find(|(known, _)| known.id == site.id) {
                    Some((_, weeks)) => weeks.push(week),
                    None => by_site.push((site, vec![week])),
                },
                None => others.push(week),
            }
        }
        by_site.sort_by(|(a, _), (b, _)| a.name.cmp(&b.name));

        let sites: Vec<SiteReport> = by_site
            .into_iter()
            .map(|(site, monitors)| {
                let data = self.data.get(&site.id).cloned().unwrap_or_default();

                SiteReport {
                    name: site.name.clone(),
                    domain: site.domain.clone(),
                    monitors,
                    visits: data.visits,
                    lost_visits: data.lost_visits,
                    cloudflare: data.cloudflare,
                }
            })
            .collect();
        let weeks: Vec<&Week> = sites.iter().flat_map(|site| &site.monitors).chain(&others).collect();

        Ok(Digest {
            period: self.period.clone(),
            headline: headline(&weeks),
            sites,
            others,
            upcoming: upcoming(monitors, from_millis(self.window.end)).await?,
            url,
        })
    }
}

/// Une section qui échoue est omise : le rapport part quand même.
async fn site_data(clickhouse: &Clickhouse, site: &Site, monitors: &[&Monitor], window: Interval) -> SiteData {
    let Ok(today) = laravel::now().in_tz(&site.timezone).map(|now| now.date()) else {
        tracing::warn!(site = site.id, "invalid site timezone, weekly report sections skipped");

        return SiteData::default();
    };
    let to = today.saturating_sub(1.day());
    let from = today.saturating_sub(PERIOD_DAYS.days());

    SiteData {
        visits: logged(site, "visits", visits(clickhouse, site, from, to).await),
        lost_visits: logged(site, "lost visits", lost_visits(clickhouse, monitors, window).await).flatten(),
        cloudflare: logged(site, "Cloudflare", cloudflare_week(clickhouse, site, from, to).await).flatten(),
    }
}

fn logged<T>(site: &Site, section: &str, result: laravel::Result<T>) -> Option<T> {
    result
        .inspect_err(|error| tracing::warn!(site = site.id, %error, "weekly report {section} unavailable"))
        .ok()
}

async fn visits(clickhouse: &Clickhouse, site: &Site, from: Date, to: Date) -> laravel::Result<Visits> {
    let scope = |from: Date, to: Date| -> laravel::Result<Scope> {
        Ok(Scope {
            site_id: site.id.cast_unsigned(),
            range: Range {
                from: to_time_date(from)?,
                to: to_time_date(to)?,
                timezone: site.timezone.clone(),
            },
            filters: Filters::default(),
            engagement_events: site.engagement_events.to_vec(),
        })
    };
    let client = clickhouse.client();
    let current = scope(from, to)?;
    let previous_to = from.saturating_sub(1.day());
    let previous = scope(previous_to.saturating_sub((PERIOD_DAYS - 1).days()), previous_to)?;

    let summary = query::summary(client, &current).await?;
    let previous_summary = query::summary(client, &previous).await?;
    let pages = query::pages(client, &current, PageList::Top, 3).await?;
    let sources = query::breakdown(client, &current, Dimension::Source, 1).await?;

    Ok(Visits {
        current: summary.visits,
        previous: previous_summary.visits,
        pages: pages.into_iter().map(|row| (row.value, row.pageviews)).collect(),
        source: sources.into_iter().next().map(|row| (row.value, row.visits)),
    })
}

/// `None` sans donnée Cloudflare sur la semaine.
async fn cloudflare_week(
    clickhouse: &Clickhouse,
    site: &Site,
    from: Date,
    to: Date,
) -> laravel::Result<Option<CloudflareWeek>> {
    let day_start =
        |date: Date| -> laravel::Result<i64> { Ok(date.at(0, 0, 0, 0).in_tz(&site.timezone)?.timestamp().as_second()) };
    let totals = pulsamet_cloudflare::totals(
        clickhouse.client(),
        site.id.cast_unsigned(),
        day_start(from)?,
        day_start(to.saturating_add(1.day()))?,
    )
    .await?;
    if totals.is_empty() {
        return Ok(None);
    }

    Ok(Some(CloudflareWeek {
        requests: cloudflare::sum(&totals, "requests", |_| true),
        visits: cloudflare::sum(&totals, "visits", |_| true),
        cache_rate: cloudflare::cache_split(&totals).map(|(hits, known)| hits as f64 / known as f64),
        blocked: cloudflare::sum(&totals, "action", |dimension| dimension == "block"),
        server_errors: cloudflare::sum(&totals, "status", |dimension| dimension == "5xx"),
    }))
}

/// Somme des estimations d'impact des incidents de la semaine, chaque période fusionnée comptée
/// une fois. Chaque incident coûte une requête ClickHouse : au-delà de `MAX_IMPACT_INCIDENTS`,
/// l'estimation est omise plutôt que de ralentir le rapport.
async fn lost_visits(clickhouse: &Clickhouse, monitors: &[&Monitor], window: Interval) -> laravel::Result<Option<u64>> {
    let ids: Vec<Uuid> = monitors.iter().map(|monitor| monitor.id).collect();
    let incidents = week_incidents(&ids, window).await?;
    if incidents.is_empty() || incidents.len() > MAX_IMPACT_INCIDENTS {
        return Ok(None);
    }

    let mut periods = HashSet::new();
    let mut lost = 0.0;
    for (incident, _) in incidents {
        let Some(monitor) = monitors.iter().find(|monitor| monitor.id == incident.monitor_id) else {
            continue;
        };
        let impact = impact::for_incident(clickhouse, monitor, &incident).await?;
        if impact["estimate"]["status"] != "available" || !periods.insert(impact["period"].to_string()) {
            continue;
        }
        lost += impact["estimate"]["lost"].as_f64().unwrap_or_default();
    }

    Ok((lost >= 1.0).then(|| lost.round() as u64))
}

fn headline(weeks: &[&Week]) -> String {
    let incidents: usize = weeks.iter().map(|week| week.incidents).sum();
    if incidents == 0 {
        return "Tout a fonctionné cette semaine.".to_owned();
    }
    let downtime: i64 = weeks.iter().map(|week| week.downtime_ms).sum();

    format!(
        "{incidents} {} cette semaine, {} d'interruption au total.",
        if incidents > 1 { "pannes" } else { "panne" },
        duration(downtime)
    )
}

fn monitor_line(week: &Week) -> String {
    let availability = week.availability.map_or_else(
        || "disponibilité inconnue".to_owned(),
        |value| format!("{} % de disponibilité", percent(value)),
    );
    let latency = week.latency_ms.map_or_else(
        || "temps de réponse inconnu".to_owned(),
        |value| format!("{value:.0} ms en moyenne"),
    );
    let incidents = match week.incidents {
        0 => "aucun incident".to_owned(),
        count => format!(
            "{count} {} ({})",
            if count > 1 { "incidents" } else { "incident" },
            duration(week.downtime_ms)
        ),
    };

    format!("{} : {availability}, {latency}, {incidents}.", week.name)
}

pub fn lost_visits_line(lost: u64) -> String {
    format!("Visites perdues estimées pendant les pannes : environ {}.", count(lost))
}

/// Les sept jours complets qui précèdent aujourd'hui.
fn period_label() -> String {
    let today = laravel::now().date();
    let (from, to) = (today.saturating_sub(PERIOD_DAYS.days()), today.saturating_sub(1.day()));
    let month = |date: Date| MONTHS[usize::from(date.month().unsigned_abs()) - 1];

    if from.month() == to.month() {
        format!("du {} au {} {}", from.day(), to.day(), month(to))
    } else {
        format!("du {} {} au {} {}", from.day(), month(from), to.day(), month(to))
    }
}

pub fn count(value: u64) -> String {
    let digits = value.to_string();
    let mut grouped = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            grouped.push('\u{202f}');
        }
        grouped.push(digit);
    }

    grouped
}

pub fn plural(value: u64, singular: &str, plural: &str) -> String {
    if value > 1 { plural } else { singular }.to_owned()
}

pub fn percent(value: f64) -> String {
    format!("{value:.2}")
        .trim_end_matches('0')
        .trim_end_matches('.')
        .replace('.', ",")
}

pub fn duration(milliseconds: i64) -> String {
    let from = Timestamp::UNIX_EPOCH;
    observed_duration(from, from + (milliseconds / 1000).seconds())
}

/// Incidents qui chevauchent la fenêtre, avec leur intervalle limité à la fenêtre.
async fn week_incidents(ids: &[Uuid], window: Interval) -> laravel::Result<Vec<(MonitorIncident, Interval)>> {
    let incidents: Vec<MonitorIncident> = MonitorIncident::query()
        .filter(MonitorIncident::monitor_id.is_in(ids.to_vec()))
        .filter(MonitorIncident::first_failure_at.lt(from_millis(window.end)))
        .get()
        .await?;
    let end = millis(now());

    Ok(incidents
        .into_iter()
        .filter_map(|incident| {
            let interval = Interval::new(millis(incident.first_failure_at), incident.ended_at.map_or(end, millis));
            let clipped = interval.intersect(window)?;

            Some((incident, clipped))
        })
        .collect())
}

/// Nombre d'incidents et durée cumulée par moniteur sur la fenêtre, chevauchements fusionnés.
async fn incidents(ids: &[Uuid], window: Interval) -> laravel::Result<HashMap<Uuid, (usize, i64)>> {
    let mut grouped: HashMap<Uuid, Vec<Interval>> = HashMap::new();
    for (incident, clipped) in week_incidents(ids, window).await? {
        grouped.entry(incident.monitor_id).or_default().push(clipped);
    }

    Ok(grouped
        .into_iter()
        .map(|(id, intervals)| {
            let merged = stats::union(&intervals);
            let total = merged.iter().map(|interval| interval.duration()).sum();

            (id, (merged.len(), total))
        })
        .collect())
}

/// Certificats et noms de domaine qui expirent dans les 30 jours, du plus proche au plus lointain.
async fn upcoming(monitors: &[&Monitor], to: Timestamp) -> laravel::Result<Vec<String>> {
    let limit = to + (UPCOMING_DAYS * 24).hours();
    let ids: Vec<Uuid> = monitors.iter().map(|monitor| monitor.id).collect();
    let domains: Vec<&str> = monitors
        .iter()
        .filter(|monitor| monitor.domain_check_enabled)
        .filter_map(|monitor| monitor.registered_domain.as_deref())
        .collect();

    let certificates: Vec<MonitorTlsState> = MonitorTlsState::query()
        .filter(MonitorTlsState::monitor_id.is_in(ids))
        .filter(MonitorTlsState::expires_at.lt(limit))
        .get()
        .await?;
    let domain_states: Vec<MonitorDomainState> = MonitorDomainState::query()
        .filter(MonitorDomainState::domain.is_in(domains.iter().map(|domain| (*domain).to_owned()).collect::<Vec<_>>()))
        .get()
        .await?;

    let mut entries: Vec<(Timestamp, String)> = Vec::new();
    for state in certificates {
        let (Some(expires_at), Some(monitor)) = (
            state.expires_at,
            monitors.iter().find(|monitor| monitor.id == state.monitor_id),
        ) else {
            continue;
        };
        entries.push((
            expires_at,
            entry(&format!("Certificat de {}", monitor.name), expires_at, to),
        ));
    }
    for state in domain_states {
        let Some(expires_at) = state
            .expires_at
            .or(state.last_reliable_expires_at)
            .filter(|at| *at < limit)
        else {
            continue;
        };
        entries.push((
            expires_at,
            entry(&format!("Nom de domaine {}", state.domain), expires_at, to),
        ));
    }
    entries.sort_by_key(|(at, _)| *at);

    Ok(entries.into_iter().map(|(_, line)| line).collect())
}

fn entry(subject: &str, expires_at: Timestamp, to: Timestamp) -> String {
    let date = expires_at.strftime("%d/%m/%Y");
    if expires_at < to {
        format!("{subject} : expiré le {date}.")
    } else {
        format!("{subject} : expire le {date}.")
    }
}
