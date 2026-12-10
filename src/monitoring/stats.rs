//! Statistiques d'un moniteur sur une période : disponibilité, couverture, latences et indisponibilité.

use std::collections::HashMap;

use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use pulsamet_monitoring::stats::{self, Interval, LatencySummary};
use pulsamet_monitoring::store::{self, Period};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::models::{Monitor, MonitorIncident};
use crate::monitoring::{maintenance, millis, now, to_offset};
use crate::services::clickhouse::Clickhouse;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Enum)]
pub enum Range {
    #[serde(rename = "24h")]
    Day,
    #[default]
    #[serde(rename = "7d")]
    Week,
    #[serde(rename = "30d")]
    Month,
    #[serde(rename = "90d")]
    Quarter,
}

impl Range {
    pub fn hours(self) -> i64 {
        match self {
            Self::Day => 24,
            Self::Week => 24 * 7,
            Self::Month => 24 * 30,
            Self::Quarter => 24 * 90,
        }
    }

    /// Tranches du graphique de latence : environ cent points quelle que soit la période.
    pub fn bucket_seconds(self) -> u32 {
        match self {
            Self::Day => 15 * 60,
            Self::Week => 2 * 3600,
            Self::Month => 6 * 3600,
            Self::Quarter => 24 * 3600,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Day => "24h",
            Self::Week => "7d",
            Self::Month => "30d",
            Self::Quarter => "90d",
        }
    }
}

pub struct Window {
    pub from: Timestamp,
    pub to: Timestamp,
}

impl Window {
    pub fn ending_now(range: Range) -> Self {
        let to = now();

        Self {
            from: to - range.hours().hours(),
            to,
        }
    }

    fn period(&self, monitor: &Monitor) -> Period {
        Period {
            monitor_id: monitor.id,
            from: to_offset(self.from),
            to: to_offset(self.to),
        }
    }

    fn interval(&self) -> Interval {
        Interval::new(millis(self.from), millis(self.to))
    }
}

/// Disponibilité des contrôles périodiques ; `None` signifie « données insuffisantes ».
pub async fn availability(clickhouse: &Clickhouse, monitor: &Monitor, window: &Window) -> laravel::Result<Option<f64>> {
    let counts = store::counts(clickhouse.client(), &window.period(monitor), monitor.kind.as_str()).await?;

    Ok(stats::availability(counts.up, counts.valid))
}

pub async fn summary(clickhouse: &Clickhouse, monitor: &Monitor, window: &Window) -> laravel::Result<Value> {
    let client = clickhouse.client();
    let period = window.period(monitor);
    let kind = monitor.kind.as_str();
    let (counts, latencies) = tokio::try_join!(
        store::counts(client, &period, kind),
        store::latencies(client, &period, kind)
    )?;

    let observed_from = window.from.max(monitor.created_at);
    let expected = (millis(window.to) - millis(observed_from)).max(0) / (i64::from(monitor.interval_seconds) * 1000);
    let coverage = (expected > 0).then(|| (counts.observed as f64 / expected as f64).min(1.0) * 100.0);

    let incidents = incident_intervals(monitor, window).await?;
    let holds = maintenance::monitor_intervals(monitor.id, window.from, window.to).await?;
    let downtime = stats::covered(&incidents, window.interval());
    let downtime_outside_maintenance = stats::covered(&stats::subtract(&incidents, &holds), window.interval());

    Ok(json!({
        "availability": stats::availability(counts.up, counts.valid),
        "availability_outside_maintenance": stats::availability(counts.up_outside_maintenance, counts.valid_outside_maintenance),
        "observed_checks": counts.observed,
        "valid_checks": counts.valid,
        "expected_checks": expected,
        "coverage": coverage,
        "latency": LatencySummary::from_sorted(&latencies),
        "downtime_ms": downtime,
        "downtime_outside_maintenance_ms": downtime_outside_maintenance,
        "incidents": incidents.len(),
    }))
}

pub async fn daily(
    clickhouse: &Clickhouse,
    monitor: &Monitor,
    window: &Window,
    timezone: &str,
) -> laravel::Result<Value> {
    let days = store::days(
        clickhouse.client(),
        &window.period(monitor),
        monitor.kind.as_str(),
        timezone,
    )
    .await?;

    Ok(days
        .into_iter()
        .map(|day| {
            json!({
                "day": day.day,
                "up": day.up,
                "down": day.down,
                "unknown": day.unknown,
                "availability": stats::availability(day.up, day.up + day.down),
                "status": day_status(day.up, day.down),
            })
        })
        .collect())
}

/// Les `count` derniers jours de chaque moniteur, sans trou : un jour sans contrôle est « unknown ».
/// Une requête par fuseau horaire distinct (en pratique un ou deux), pas une par moniteur.
pub async fn daily_recent(
    clickhouse: &Clickhouse,
    monitors: &[(&Monitor, &str)],
    count: u32,
) -> laravel::Result<HashMap<Uuid, Vec<Value>>> {
    let mut by_timezone: HashMap<&str, Vec<&Monitor>> = HashMap::new();
    for (monitor, timezone) in monitors {
        by_timezone.entry(timezone).or_default().push(monitor);
    }

    let to = now();
    let from = to - ((i64::from(count) + 1) * 24).hours();
    let mut histories = HashMap::with_capacity(monitors.len());

    for (timezone, group) in by_timezone {
        let ids: Vec<Uuid> = group.iter().map(|monitor| monitor.id).collect();
        let (rows, calendar) = tokio::try_join!(
            store::days_by_monitor(clickhouse.client(), &ids, to_offset(from), to_offset(to), timezone),
            store::last_days(clickhouse.client(), count, timezone),
        )?;

        for monitor in group {
            let known: HashMap<&str, &store::MonitorDay> = rows
                .iter()
                .filter(|row| row.monitor_id == monitor.id && row.monitor_type == monitor.kind.as_str())
                .map(|row| (row.day.as_str(), row))
                .collect();
            let days = calendar
                .iter()
                .map(|day| {
                    let (up, down, unknown) = known
                        .get(day.as_str())
                        .map_or((0, 0, 0), |row| (row.up, row.down, row.unknown));

                    json!({
                        "day": day,
                        "up": up,
                        "down": down,
                        "unknown": unknown,
                        "availability": stats::availability(up, up + down),
                        "status": day_status(up, down),
                    })
                })
                .collect();
            histories.insert(monitor.id, days);
        }
    }

    Ok(histories)
}

/// Vert sans échec, rouge sans succès, orange pour une journée partiellement en panne, gris sans mesure valide.
fn day_status(up: u64, down: u64) -> &'static str {
    match (up, down) {
        (0, 0) => "unknown",
        (_, 0) => "up",
        (0, _) => "down",
        _ => "partial",
    }
}

pub async fn latency_series(
    clickhouse: &Clickhouse,
    monitor: &Monitor,
    range: Range,
    window: &Window,
) -> laravel::Result<Value> {
    let buckets = store::latency_buckets(
        clickhouse.client(),
        &window.period(monitor),
        monitor.kind.as_str(),
        range.bucket_seconds(),
    )
    .await?;

    Ok(buckets
        .into_iter()
        .map(|bucket| {
            json!({
                "at": bucket.start_ms,
                "latency_ms": bucket.average_latency_ms.filter(|value| value.is_finite()),
                "up": bucket.up,
                "down": bucket.down,
            })
        })
        .collect())
}

/// Incidents du moniteur ramenés à la fenêtre, fusionnés pour ne jamais compter deux fois le même instant.
pub async fn incident_intervals(monitor: &Monitor, window: &Window) -> laravel::Result<Vec<Interval>> {
    let incidents = MonitorIncident::query()
        .filter(MonitorIncident::monitor_id.eq(monitor.id))
        .filter(MonitorIncident::first_failure_at.lt(window.to))
        .get()
        .await?;
    let end = millis(now());

    let intervals: Vec<Interval> = incidents
        .iter()
        .filter_map(|incident| {
            let interval = Interval::new(millis(incident.first_failure_at), incident.ended_at.map_or(end, millis));
            interval.intersect(window.interval())
        })
        .collect();

    Ok(stats::union(&intervals))
}
