//! Résumé hebdomadaire du monitoring, envoyé par e-mail aux canaux qui l'ont demandé.

use std::collections::HashMap;

use laravel::mail;
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use pulsamet_monitoring::stats::{self, Interval};
use pulsamet_monitoring::store;

use crate::mail::MonitoringDigest;
use crate::models::{ChannelType, Monitor, MonitorDomainState, MonitorIncident, MonitorTlsState, NotificationChannel};
use crate::monitoring::notifications::observed_duration;
use crate::monitoring::{millis, now, to_offset};
use crate::services::clickhouse::Clickhouse;

const PERIOD_DAYS: i64 = 7;
const UPCOMING_DAYS: i64 = 30;

/// Tâche planifiée : envoie le résumé des sept derniers jours aux canaux e-mail abonnés.
pub async fn send_weekly(clickhouse: Inject<Clickhouse>) -> laravel::Result<()> {
    send(&clickhouse).await
}

pub async fn send(clickhouse: &Clickhouse) -> laravel::Result<()> {
    let channels: Vec<NotificationChannel> = NotificationChannel::query()
        .filter(NotificationChannel::kind.eq(ChannelType::Email))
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

    let lines = lines(clickhouse, &monitors).await?;
    let url = format!("{}/monitors", laravel::config().app.url.trim_end_matches('/'));
    for channel in channels {
        for recipient in &channel.settings.recipients {
            mail::to(recipient.as_str())
                .send(MonitoringDigest {
                    title: "Pulsamet - résumé hebdomadaire du monitoring".to_owned(),
                    lines: lines.clone(),
                    url: url.clone(),
                })
                .await?;
        }
    }

    Ok(())
}

struct Week {
    availability: Option<f64>,
    latency_ms: Option<f64>,
    incidents: usize,
    downtime_ms: i64,
}

async fn lines(clickhouse: &Clickhouse, monitors: &[Monitor]) -> laravel::Result<Vec<String>> {
    let to = now();
    let from = to - (PERIOD_DAYS * 24).hours();
    let ids: Vec<Uuid> = monitors.iter().map(|monitor| monitor.id).collect();
    let counts = store::counts_by_monitor(clickhouse.client(), &ids, to_offset(from), to_offset(to)).await?;
    let latencies =
        store::average_latency_by_monitor(clickhouse.client(), &ids, to_offset(from), to_offset(to)).await?;
    let incidents = incidents(&ids, Interval::new(millis(from), millis(to))).await?;

    let weeks: Vec<Week> = monitors
        .iter()
        .map(|monitor| {
            let (incident_count, downtime_ms) = incidents.get(&monitor.id).copied().unwrap_or_default();
            let monitor_counts = counts
                .iter()
                .find(|row| row.monitor_id == monitor.id && row.monitor_type == monitor.kind.as_str());

            Week {
                availability: monitor_counts.and_then(|row| stats::availability(row.up, row.valid)),
                latency_ms: latencies
                    .iter()
                    .find(|row| row.monitor_id == monitor.id && row.monitor_type == monitor.kind.as_str())
                    .map(|row| row.average_ms),
                incidents: incident_count,
                downtime_ms,
            }
        })
        .collect();

    let mut lines = vec![headline(&weeks)];
    for (monitor, week) in monitors.iter().zip(&weeks) {
        lines.push(monitor_line(monitor, week));
    }
    lines.extend(upcoming(monitors, to).await?);

    Ok(lines)
}

fn headline(weeks: &[Week]) -> String {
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

fn monitor_line(monitor: &Monitor, week: &Week) -> String {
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

    format!("{} : {availability}, {latency}, {incidents}.", monitor.name)
}

fn percent(value: f64) -> String {
    format!("{value:.2}")
        .trim_end_matches('0')
        .trim_end_matches('.')
        .replace('.', ",")
}

fn duration(milliseconds: i64) -> String {
    let from = Timestamp::UNIX_EPOCH;
    observed_duration(from, from + (milliseconds / 1000).seconds())
}

/// Nombre d'incidents et durée cumulée par moniteur sur la fenêtre, chevauchements fusionnés.
async fn incidents(ids: &[Uuid], window: Interval) -> laravel::Result<HashMap<Uuid, (usize, i64)>> {
    let incidents: Vec<MonitorIncident> = MonitorIncident::query()
        .filter(MonitorIncident::monitor_id.is_in(ids.to_vec()))
        .filter(MonitorIncident::first_failure_at.lt(Timestamp::from_millisecond(window.end).unwrap_or(now())))
        .get()
        .await?;
    let end = millis(now());

    let mut grouped: HashMap<Uuid, Vec<Interval>> = HashMap::new();
    for incident in incidents {
        let interval = Interval::new(millis(incident.first_failure_at), incident.ended_at.map_or(end, millis));
        if let Some(clipped) = interval.intersect(window) {
            grouped.entry(incident.monitor_id).or_default().push(clipped);
        }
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
async fn upcoming(monitors: &[Monitor], to: Timestamp) -> laravel::Result<Vec<String>> {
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

    let mut lines = Vec::new();
    if !entries.is_empty() {
        lines.push("À renouveler dans les 30 prochains jours :".to_owned());
        lines.extend(entries.into_iter().map(|(_, line)| line));
    }

    Ok(lines)
}

fn entry(subject: &str, expires_at: Timestamp, to: Timestamp) -> String {
    let date = expires_at.strftime("%d/%m/%Y");
    if expires_at < to {
        format!("{subject} : expiré le {date}.")
    } else {
        format!("{subject} : expire le {date}.")
    }
}
