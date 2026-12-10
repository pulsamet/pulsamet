//! Statistiques de la page Cloudflare d'un site : totaux, comparaison avec la période précédente,
//! répartitions et courbe du trafic. Une période sans donnée reste vide, jamais à zéro.

use std::collections::BTreeMap;

use laravel::prelude::*;
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use pulsamet_analytics::query::{self, Scope};
use pulsamet_cloudflare::{Point, Total, bounds, series, totals};
use serde_json::{Value, json};

use crate::services::clickhouse::Clickhouse;

const SERIES_STEP_SECONDS: u32 = 900;
const BREAKDOWN_LIMIT: usize = 50;

pub async fn stats(
    clickhouse: &Clickhouse,
    site_id: i64,
    timezone: &str,
    from: Date,
    to: Date,
    analytics: &Scope,
) -> laravel::Result<Value> {
    let client = clickhouse.client();
    let id = site_id.cast_unsigned();

    let start = day_start(from, timezone)?;
    let end = day_start(to.saturating_add(1.day()), timezone)?;
    let length = i64::from((to - from).get_days()) + 1;
    let previous_start = day_start(
        from.saturating_sub(1.day()).saturating_sub((length - 1).days()),
        timezone,
    )?;

    let current = totals(client, id, start, end).await?;
    let known = bounds(client, id).await?;
    let previous = match known {
        Some(known) if known.first <= previous_start => totals(client, id, previous_start, start).await?,
        _ => Vec::new(),
    };
    let points = series(client, id, "requests", start, end, SERIES_STEP_SECONDS).await?;
    let slots = slots(from, to, timezone)?;
    let visit_points = series(client, id, "visits", start, end, SERIES_STEP_SECONDS).await?;
    let values = fill(&points, &slots);
    let visit_values = fill(&visit_points, &slots);
    let pulsamet_visits = match query::summary(client, analytics).await {
        Ok(summary) => Some(summary.visits),
        Err(error) => {
            tracing::warn!(%error, "Pulsamet visits unavailable for the Cloudflare page");

            None
        }
    };

    Ok(json!({
        "empty": current.is_empty(),
        "kpis": {
            "requests": kpi(&current, &previous, "requests", |_| true),
            "visits": kpi(&current, &previous, "visits", |_| true),
            "bytes": kpi(&current, &previous, "bytes", |_| true),
            "blocked": kpi(&current, &previous, "action", |dimension| dimension == "block"),
            "cache": cache(&current, &previous),
        },
        "pulsametVisits": pulsamet_visits,
        "estimated": estimated(&current),
        "series": slots.iter().zip(values.into_iter().zip(visit_values)).map(|(slot, (requests, visits))| json!({
            "bucket": local(slot.start, timezone).unwrap_or_default(),
            "requests": requests,
            "visits": visits,
        })).collect::<Vec<_>>(),
        "cache": rows(&current, "cache", |_| true),
        "classes": rows(&current, "status", |dimension| dimension.ends_with("xx")),
        "codes": rows(&current, "status", |dimension| !dimension.ends_with("xx")),
        "countries": rows(&current, "country", |_| true),
        "actions": rows(&current, "action", |_| true),
    }))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Slot {
    pub start: i64,
    pub end: i64,
}

/// Une heure par créneau pour un seul jour, sinon un jour du site par créneau.
pub fn slots(from: Date, to: Date, timezone: &str) -> laravel::Result<Vec<Slot>> {
    let start = day_start(from, timezone)?;
    let end = day_start(to.saturating_add(1.day()), timezone)?;

    if from == to {
        return Ok((start..end)
            .step_by(3600)
            .map(|at| Slot {
                start: at,
                end: (at + 3600).min(end),
            })
            .collect());
    }

    let mut slots = Vec::new();
    let mut day = from;
    while day <= to {
        let next = day.saturating_add(1.day());
        slots.push(Slot {
            start: day_start(day, timezone)?,
            end: day_start(next, timezone)?,
        });
        day = next;
    }

    Ok(slots)
}

/// Total des points tombant dans chaque créneau, `None` quand aucun point n'y est : un trou n'est pas zéro.
pub fn fill(points: &[Point], slots: &[Slot]) -> Vec<Option<u64>> {
    let mut by_slot: BTreeMap<i64, u64> = BTreeMap::new();
    for point in points.iter().filter(|point| point.dimension.is_empty()) {
        *by_slot.entry(point.at).or_default() += point.value;
    }

    slots
        .iter()
        .map(|slot| {
            let mut inside = by_slot.range(slot.start..slot.end).map(|(_, value)| *value).peekable();
            inside.peek()?;

            Some(inside.sum())
        })
        .collect()
}

fn day_start(date: Date, timezone: &str) -> laravel::Result<i64> {
    Ok(date.at(0, 0, 0, 0).in_tz(timezone)?.timestamp().as_second())
}

fn local(seconds: i64, timezone: &str) -> laravel::Result<String> {
    Ok(Timestamp::from_second(seconds)?
        .in_tz(timezone)?
        .format("%Y-%m-%dT%H:%M:%S")
        .to_string())
}

/// Somme des dimensions retenues, `None` si la métrique n'a aucune ligne sur la période.
fn sum(totals: &[Total], metric: &str, keep: impl Fn(&str) -> bool) -> Option<u64> {
    let mut rows = totals.iter().filter(|total| total.metric == metric).peekable();
    rows.peek()?;

    Some(
        rows.filter(|total| keep(&total.dimension))
            .map(|total| total.value)
            .sum(),
    )
}

fn kpi(current: &[Total], previous: &[Total], metric: &str, keep: impl Fn(&str) -> bool + Copy) -> Value {
    json!({ "value": sum(current, metric, keep), "previous": sum(previous, metric, keep) })
}

/// Requêtes servies depuis le cache sur celles qui l'ont atteint : `none` marque une réponse
/// donnée avant le cache (blocage, défi), `unknown` un statut absent.
fn cache_split(totals: &[Total]) -> Option<(u64, u64)> {
    let reached = |status: &str| !matches!(status, "" | "unknown" | "none");
    let known = sum(totals, "cache", reached).filter(|known| *known > 0)?;

    Some((
        sum(totals, "cache", |status| status == "hit").unwrap_or_default(),
        known,
    ))
}

fn cache(current: &[Total], previous: &[Total]) -> Value {
    let rate = |split: Option<(u64, u64)>| split.map(|(hits, known)| hits as f64 / known as f64);
    let (hits, known) = cache_split(current).unzip();

    json!({
        "hits": hits,
        "known": known,
        "rate": rate(cache_split(current)),
        "previousRate": rate(cache_split(previous)),
    })
}

fn estimated(totals: &[Total]) -> Value {
    let any = |metric: &str| totals.iter().any(|total| total.metric == metric && total.estimated);

    json!({
        "requests": any("requests"),
        "visits": any("visits"),
        "bytes": any("bytes"),
        "cache": any("cache"),
        "status": any("status"),
        "country": any("country"),
        "action": any("action"),
    })
}

fn rows(totals: &[Total], metric: &str, keep: impl Fn(&str) -> bool) -> Vec<Value> {
    let mut found: Vec<&Total> = totals
        .iter()
        .filter(|total| total.metric == metric && keep(&total.dimension))
        .collect();
    found.sort_by(|a, b| b.value.cmp(&a.value).then_with(|| a.dimension.cmp(&b.dimension)));

    found
        .into_iter()
        .take(BREAKDOWN_LIMIT)
        .map(|total| json!({ "value": total.dimension, "requests": total.value }))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn point(at: i64, value: u64) -> Point {
        Point {
            at,
            dimension: String::new(),
            value,
            estimated: false,
        }
    }

    fn total(metric: &str, dimension: &str, value: u64) -> Total {
        Total {
            metric: metric.to_owned(),
            dimension: dimension.to_owned(),
            value,
            estimated: false,
            buckets: 1,
        }
    }

    #[test]
    fn a_slot_without_a_point_is_a_gap_not_a_zero() {
        let slots = [
            Slot { start: 0, end: 3600 },
            Slot { start: 3600, end: 7200 },
            Slot {
                start: 7200,
                end: 10_800,
            },
        ];
        let points = [point(0, 5), point(900, 7), point(7200, 0)];

        assert_eq!(fill(&points, &slots), vec![Some(12), None, Some(0)]);
    }

    #[test]
    fn the_cache_rate_ignores_requests_that_never_reached_the_cache() {
        let totals = [
            total("cache", "hit", 60),
            total("cache", "miss", 40),
            total("cache", "unknown", 900),
            total("cache", "none", 700),
        ];

        assert_eq!(cache_split(&totals), Some((60, 100)));
        assert_eq!(cache_split(&[total("cache", "unknown", 5)]), None);
        assert_eq!(cache_split(&[]), None);
    }

    #[test]
    fn a_metric_without_rows_has_no_total() {
        let totals = [total("action", "challenge", 3)];

        assert_eq!(sum(&totals, "action", |dimension| dimension == "block"), Some(0));
        assert_eq!(sum(&totals, "requests", |_| true), None);
    }
}
