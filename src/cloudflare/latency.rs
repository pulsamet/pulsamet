//! Temps de réponse de l'origine mesuré par Cloudflare pour les vrais visiteurs, regroupé au pas
//! du graphique du moniteur.

use std::collections::BTreeMap;

use pulsamet_cloudflare::{OriginLatency, floor_to, origin_latency};
use serde::Serialize;

use crate::cloudflare::connection::find;
use crate::services::clickhouse::Clickhouse;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Point {
    /// Début du créneau, millisecondes Unix.
    pub at: i64,
    pub p50: u64,
    pub p95: u64,
    pub requests: u64,
}

/// `None` sans intégration Cloudflare ni mesure sur la période.
pub async fn real_user(
    clickhouse: &Clickhouse,
    site_id: i64,
    from: i64,
    to: i64,
    step_seconds: i64,
) -> laravel::Result<Option<Vec<Point>>> {
    if find(site_id).await?.is_none() {
        return Ok(None);
    }

    let slots = origin_latency(clickhouse.client(), site_id.cast_unsigned(), from, to).await?;
    let points = aggregate(&slots, step_seconds);

    Ok((!points.is_empty()).then_some(points))
}

/// Moyenne des centiles des créneaux, pondérée par leur nombre de requêtes : une approximation,
/// un centile exact sur plusieurs créneaux demanderait les requêtes elles-mêmes.
fn aggregate(slots: &[OriginLatency], step_seconds: i64) -> Vec<Point> {
    let step = step_seconds.max(1);
    let mut groups: BTreeMap<i64, (u128, u128, u64)> = BTreeMap::new();

    for slot in slots.iter().filter(|slot| slot.requests > 0) {
        let group = groups.entry(floor_to(slot.at, step)).or_default();
        group.0 += u128::from(slot.p50) * u128::from(slot.requests);
        group.1 += u128::from(slot.p95) * u128::from(slot.requests);
        group.2 += slot.requests;
    }

    groups
        .into_iter()
        .map(|(at, (p50, p95, requests))| {
            let weight = u128::from(requests);
            Point {
                at: at * 1000,
                p50: ((p50 + weight / 2) / weight) as u64,
                p95: ((p95 + weight / 2) / weight) as u64,
                requests,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn slot(at: i64, p50: u64, p95: u64, requests: u64) -> OriginLatency {
        OriginLatency { at, p50, p95, requests }
    }

    #[test]
    fn slots_are_grouped_by_step_and_weighted_by_requests() {
        let slots = [
            slot(3600, 100, 400, 10),
            slot(3900, 200, 700, 30),
            slot(7200, 50, 90, 5),
        ];

        let points = aggregate(&slots, 3600);

        assert_eq!(
            points,
            [
                Point {
                    at: 3_600_000,
                    p50: 175,
                    p95: 625,
                    requests: 40
                },
                Point {
                    at: 7_200_000,
                    p50: 50,
                    p95: 90,
                    requests: 5
                },
            ]
        );
    }

    #[test]
    fn slots_without_requests_are_ignored() {
        assert!(aggregate(&[slot(0, 100, 200, 0)], 900).is_empty());
    }
}
