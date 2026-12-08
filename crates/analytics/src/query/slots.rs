use clickhouse::{Client, Row};
use serde::Deserialize;

use crate::error::Result;

#[derive(Debug, Clone, PartialEq, Eq, Row, Deserialize)]
pub struct SlotVisits {
    /// Début de la tranche en millisecondes Unix.
    pub start_ms: i64,
    pub visits: u64,
}

/// Visites commencées par tranche de `slot_seconds` dans `[from_ms, to_ms[` ; une tranche sans visite est absente.
pub async fn visits_per_slot(
    client: &Client,
    site_id: u64,
    from_ms: i64,
    to_ms: i64,
    slot_seconds: u32,
) -> Result<Vec<SlotVisits>> {
    let rows = client
        .query(
            "SELECT toUnixTimestamp64Milli(toDateTime64(toStartOfInterval(started_at, toIntervalSecond({slot:UInt32})), 3, 'UTC')) AS start_ms,
                count() AS visits
            FROM (
                SELECT visit_id, min(occurred_at) AS started_at
                FROM events FINAL
                WHERE site_id = {site:UInt64}
                    AND occurred_at >= fromUnixTimestamp64Milli({from:Int64}, 'UTC')
                    AND occurred_at < fromUnixTimestamp64Milli({to:Int64}, 'UTC')
                GROUP BY visit_id
            )
            GROUP BY start_ms
            ORDER BY start_ms",
        )
        .param("slot", slot_seconds)
        .param("site", site_id)
        .param("from", from_ms)
        .param("to", to_ms)
        .fetch_all()
        .await?;

    Ok(rows)
}
