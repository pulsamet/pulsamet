use clickhouse::{Client, Row};
use serde::Deserialize;

use crate::error::Result;

#[derive(Debug, Clone, PartialEq, Row, Deserialize)]
pub struct ServerUsage {
    pub memory_bytes: u64,
    pub cpu_percent: f64,
    pub disk_bytes: u64,
    pub events: u64,
    pub uptime_seconds: u64,
}

/// Ce que consomme le serveur ClickHouse. `MemoryShared` et `CGroupMemoryUsed` comptent son exécutable
/// et ses fichiers gardés en cache par Linux (450 Mo au repos), que le système libère au besoin.
pub async fn server_usage(client: &Client) -> Result<ServerUsage> {
    Ok(client
        .query(
            "SELECT
                toUInt64(greatest(
                    sumIf(value, metric = 'MemoryResident') - sumIf(value, metric = 'MemoryShared'),
                    0
                )) AS memory_bytes,
                sumIf(value, metric IN ('CGroupUserTime', 'CGroupSystemTime')) * 100 AS cpu_percent,
                ifNull((SELECT sum(bytes_on_disk) FROM system.parts WHERE active AND database = currentDatabase()), 0)
                    AS disk_bytes,
                ifNull((SELECT count() FROM events), 0) AS events,
                toUInt64(sumIf(value, metric = 'Uptime')) AS uptime_seconds
            FROM system.asynchronous_metrics",
        )
        .fetch_one()
        .await?)
}
