//! Corrélation Analytics / Monitoring : visites potentiellement perdues pendant un incident.
//!
//! Les incidents simultanés des moniteurs d'un même site forment une seule période (union), pour
//! ne jamais compter deux fois les mêmes visites. Les créneaux de référence sont les mêmes heures
//! locales des quatre semaines précédentes, hors incidents, maintenances et avant la collecte.

use std::collections::HashMap;

use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use laravel::time::tz::TimeZone;
use pulsamet_analytics::query::visits_per_slot;
use pulsamet_monitoring::impact::{self, Estimate, Slot};
use pulsamet_monitoring::stats::{self, Interval};
use serde_json::{Value, json};

use crate::models::{Monitor, MonitorIncident, Site};
use crate::monitoring::{from_millis, maintenance, millis, now};
use crate::services::clickhouse::Clickhouse;

pub const SLOT_SECONDS: i64 = 15 * 60;
pub(crate) const REFERENCE_WEEKS: i64 = 4;
/// Au-delà, la comparaison hebdomadaire perd son sens.
const MAX_DURATION_MS: i64 = 14 * 24 * 3600 * 1000;
/// Remonte jusqu'aux créneaux de référence les plus anciens, changements d'heure compris.
const OUTAGES_MARGIN_MS: i64 = (REFERENCE_WEEKS * 7 + 2) * 24 * 3600 * 1000;

pub async fn for_incident(
    clickhouse: &Clickhouse,
    monitor: &Monitor,
    incident: &MonitorIncident,
) -> laravel::Result<Value> {
    let Some(site_id) = monitor.site_id else {
        return Ok(unavailable("Ce moniteur n'est associé à aucun site Analytics."));
    };
    let Some(site) = Site::find(site_id).await? else {
        return Ok(unavailable("Le site associé n'existe plus."));
    };
    let Ok(tz) = TimeZone::get(&site.timezone) else {
        return Ok(unavailable("Le fuseau horaire du site est invalide."));
    };

    let own = Interval::new(
        millis(incident.first_failure_at),
        millis(incident.ended_at.unwrap_or_else(now)),
    );
    let oldest = from_millis(own.start - MAX_DURATION_MS - OUTAGES_MARGIN_MS);
    let outages = site_outages(&site, oldest, now()).await?;
    let Some(period) = outages.iter().copied().find(|outage| outage.intersect(own).is_some()) else {
        return Ok(unavailable("Période d'incident vide."));
    };
    if period.duration() > MAX_DURATION_MS {
        return Ok(unavailable("Incident trop long pour une comparaison hebdomadaire."));
    }

    let holds = site_maintenance(&site, period, &tz).await?;
    let excluded = stats::union(&[outages.clone(), holds].concat());
    let collection_start = millis(site.created_at);

    let slot_ms = SLOT_SECONDS * 1000;
    let first_slot = period.start - period.start.rem_euclid(slot_ms);
    let reference_start = shift_weeks(first_slot, REFERENCE_WEEKS, &tz);
    let visits: HashMap<i64, u64> = visits_per_slot(
        clickhouse.client(),
        u64::try_from(site.id).unwrap_or_default(),
        reference_start,
        period.end,
        SLOT_SECONDS as u32,
    )
    .await?
    .into_iter()
    .map(|row| (row.start_ms, row.visits))
    .collect();

    let slots: Vec<Slot> = (0..)
        .map(|index| first_slot + index * slot_ms)
        .take_while(|start| *start < period.end)
        .map(|start| {
            let slot = Interval::new(start, start + slot_ms);
            let covered = slot.intersect(period).map_or(0, Interval::duration);
            let fraction = covered as f64 / slot_ms as f64;
            let references = (1..=REFERENCE_WEEKS)
                .map(|weeks| shift_weeks(start, weeks, &tz))
                .filter(|reference| *reference >= collection_start)
                .filter(|reference| stats::covered(&excluded, Interval::new(*reference, reference + slot_ms)) == 0)
                .map(|reference| visits.get(&reference).copied().unwrap_or(0))
                .collect();

            Slot {
                start_ms: start,
                fraction,
                observed: (visits.get(&start).copied().unwrap_or(0) as f64 * fraction).round() as u64,
                references,
            }
        })
        .collect();

    let estimate = impact::estimate(&slots);

    Ok(json!({
        "estimate": estimate,
        "period": { "from": from_millis(period.start), "to": from_millis(period.end) },
        "reference": { "from": from_millis(reference_start), "to": from_millis(shift_weeks(period.end, 1, &tz)), "weeks": REFERENCE_WEEKS },
        "mergedIncidents": period != own.intersect(period).unwrap_or(own),
        "slotMinutes": SLOT_SECONDS / 60,
        "notice": "Estimation fondée sur une corrélation, pas sur une causalité : une absence de données ne prouve pas une absence de visites.",
    }))
}

/// Même heure locale `weeks` semaines plus tôt : suit les changements d'heure du site.
pub(crate) fn shift_weeks(at_ms: i64, weeks: i64, tz: &TimeZone) -> i64 {
    from_millis(at_ms)
        .to_zoned_datetime(tz.clone())
        .checked_sub((weeks * 7).days())
        .map_or(at_ms - weeks * 7 * 24 * 3600 * 1000, |zoned| {
            zoned.timestamp().as_millisecond()
        })
}

async fn site_monitor_ids(site: &Site) -> laravel::Result<Vec<Uuid>> {
    Monitor::query()
        .filter(Monitor::site_id.eq(site.id))
        .pluck(Monitor::id)
        .await
}

/// Incidents de tous les moniteurs du site, fusionnés. Ceux terminés avant `since` sont ignorés :
/// ils sont trop anciens pour toucher la période ou ses créneaux de référence.
async fn site_outages(site: &Site, since: Timestamp, until: Timestamp) -> laravel::Result<Vec<Interval>> {
    let incidents = MonitorIncident::query()
        .filter(
            MonitorIncident::monitor_id.is_in(site_monitor_ids(site).await?)
                & (MonitorIncident::ended_at.is_null() | MonitorIncident::ended_at.ge(since)),
        )
        .get()
        .await?;
    let intervals: Vec<Interval> = incidents
        .iter()
        .map(|incident| {
            Interval::new(
                millis(incident.first_failure_at),
                millis(incident.ended_at.unwrap_or(until)),
            )
        })
        .collect();

    Ok(stats::union(&intervals))
}

async fn site_maintenance(site: &Site, period: Interval, tz: &TimeZone) -> laravel::Result<Vec<Interval>> {
    let from = from_millis(shift_weeks(period.start, REFERENCE_WEEKS, tz) - SLOT_SECONDS * 1000);
    let to = from_millis(period.end);

    maintenance::monitors_intervals(&site_monitor_ids(site).await?, from, to).await
}

fn unavailable(reason: &str) -> Value {
    json!({
        "estimate": Estimate::Unavailable { reason: reason.to_owned() },
        "notice": "Estimation indisponible.",
    })
}
