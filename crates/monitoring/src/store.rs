//! Historique des vérifications dans ClickHouse.
//!
//! PostgreSQL reste la source de vérité des travaux : chaque résultat y est d'abord écrit, puis
//! recopié ici avec son identifiant stable. ClickHouse ne garantit pas l'unicité, d'où le moteur
//! `ReplacingMergeTree` et la lecture avec `FINAL` : une copie rejouée ne compte qu'une fois.

use clickhouse::{Client, Row};
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use uuid::Uuid;

pub use clickhouse::error::{Error, Result};

const MIGRATIONS: &[(&str, &str)] = &[(
    "monitoring_0001_create_monitor_checks",
    include_str!("../migrations/0001_create_monitor_checks.sql"),
)];

const CREATE_TRACKING_TABLE: &str = "CREATE TABLE IF NOT EXISTS pulsamet_migrations (
    name String,
    applied_at DateTime
) ENGINE = MergeTree ORDER BY name";

/// Applique les migrations du module en attente et renvoie leurs noms.
pub async fn migrate(client: &Client) -> Result<Vec<String>> {
    client.query(CREATE_TRACKING_TABLE).execute().await?;
    let applied: Vec<String> = client.query("SELECT name FROM pulsamet_migrations").fetch_all().await?;

    let mut newly_applied = Vec::new();
    for (name, sql) in MIGRATIONS {
        if applied.iter().any(|done| done == name) {
            continue;
        }
        client.query(sql).execute().await?;
        client
            .query("INSERT INTO pulsamet_migrations (name, applied_at) SELECT {name:String}, now()")
            .param("name", name)
            .execute()
            .await?;
        newly_applied.push((*name).to_owned());
    }

    Ok(newly_applied)
}

#[derive(Debug, Clone, PartialEq, Row, Serialize, Deserialize)]
pub struct CheckRow {
    #[serde(with = "clickhouse::serde::uuid")]
    pub check_id: Uuid,
    #[serde(with = "clickhouse::serde::uuid")]
    pub monitor_id: Uuid,
    /// Site Analytics associé, 0 sinon.
    pub site_id: u64,
    #[serde(with = "clickhouse::serde::time::datetime64::millis")]
    pub scheduled_at: OffsetDateTime,
    #[serde(with = "clickhouse::serde::time::datetime64::millis")]
    pub checked_at: OffsetDateTime,
    /// `periodic`, `retry` ou `manual`.
    pub kind: String,
    /// `up`, `down` ou `unknown`.
    pub outcome: String,
    pub monitor_type: String,
    pub config_version: u32,
    pub status_code: Option<u16>,
    pub latency_ms: Option<u32>,
    pub total_duration_ms: Option<u32>,
    pub content_match: Option<bool>,
    pub assertion_passed: Option<bool>,
    pub error_category: String,
    pub detail: String,
    pub dns_records: Vec<String>,
    pub in_maintenance: bool,
    /// `native` ou `imported`.
    pub origin: String,
    pub probe_id: String,
}

pub async fn insert_checks(client: &Client, rows: &[CheckRow]) -> Result<()> {
    if rows.is_empty() {
        return Ok(());
    }

    let mut insert = client.insert::<CheckRow>("monitor_checks").await?;
    for row in rows {
        insert.write(row).await?;
    }

    insert.end().await
}

pub async fn delete_monitor_checks(client: &Client, monitor_id: Uuid) -> Result<()> {
    client
        .query("DELETE FROM monitor_checks WHERE monitor_id = {monitor:UUID}")
        .param("monitor", monitor_id)
        .execute()
        .await
}

pub async fn delete_checks_before(client: &Client, cutoff: OffsetDateTime) -> Result<()> {
    client
        .query("DELETE FROM monitor_checks WHERE checked_at < fromUnixTimestamp64Milli({cutoff:Int64}, 'UTC')")
        .param("cutoff", unix_millis(cutoff))
        .execute()
        .await
}

/// Une période de lecture : un moniteur, son type courant et un intervalle `[from, to[`.
#[derive(Debug, Clone, Copy)]
pub struct Period {
    pub monitor_id: Uuid,
    pub from: OffsetDateTime,
    pub to: OffsetDateTime,
}

const PERIOD: &str = "monitor_id = {monitor:UUID}
    AND monitor_type = {type:String}
    AND checked_at >= fromUnixTimestamp64Milli({from:Int64}, 'UTC')
    AND checked_at < fromUnixTimestamp64Milli({to:Int64}, 'UTC')";

fn scoped(client: &Client, sql: &str, period: &Period, monitor_type: &str) -> clickhouse::query::Query {
    client
        .query(&sql.replace("__PERIOD__", PERIOD))
        .param("monitor", period.monitor_id)
        .param("type", monitor_type)
        .param("from", unix_millis(period.from))
        .param("to", unix_millis(period.to))
}

/// Contrôles périodiques d'une période, seuls retenus pour la disponibilité.
#[derive(Debug, Clone, Default, PartialEq, Eq, Row, Deserialize)]
pub struct Counts {
    pub observed: u64,
    pub valid: u64,
    pub up: u64,
    pub valid_outside_maintenance: u64,
    pub up_outside_maintenance: u64,
}

pub async fn counts(client: &Client, period: &Period, monitor_type: &str) -> Result<Counts> {
    let sql = "SELECT
            count() AS observed,
            countIf(outcome != 'unknown') AS valid,
            countIf(outcome = 'up') AS up,
            countIf(outcome != 'unknown' AND NOT in_maintenance) AS valid_outside_maintenance,
            countIf(outcome = 'up' AND NOT in_maintenance) AS up_outside_maintenance
        FROM monitor_checks FINAL
        WHERE __PERIOD__ AND kind = 'periodic'";

    scoped(client, sql, period, monitor_type).fetch_one().await
}

/// Latences des contrôles périodiques réussis, triées.
pub async fn latencies(client: &Client, period: &Period, monitor_type: &str) -> Result<Vec<u32>> {
    let sql = "SELECT assumeNotNull(latency_ms)
        FROM monitor_checks FINAL
        WHERE __PERIOD__ AND kind = 'periodic' AND outcome = 'up' AND latency_ms IS NOT NULL
        ORDER BY latency_ms";

    scoped(client, sql, period, monitor_type).fetch_all().await
}

#[derive(Debug, Clone, PartialEq, Eq, Row, Deserialize)]
pub struct Day {
    /// Date locale `YYYY-MM-DD`.
    pub day: String,
    pub up: u64,
    pub down: u64,
    pub unknown: u64,
}

pub async fn days(client: &Client, period: &Period, monitor_type: &str, timezone: &str) -> Result<Vec<Day>> {
    let sql = "SELECT toString(toDate(checked_at, {tz:String})) AS day,
            countIf(outcome = 'up') AS up,
            countIf(outcome = 'down') AS down,
            countIf(outcome = 'unknown') AS unknown
        FROM monitor_checks FINAL
        WHERE __PERIOD__ AND kind = 'periodic'
        GROUP BY day
        ORDER BY day";

    scoped(client, sql, period, monitor_type)
        .param("tz", timezone)
        .fetch_all()
        .await
}

#[derive(Debug, Clone, PartialEq, Eq, Row, Deserialize)]
pub struct MonitorDay {
    #[serde(with = "clickhouse::serde::uuid")]
    pub monitor_id: Uuid,
    pub monitor_type: String,
    /// Date locale `YYYY-MM-DD`.
    pub day: String,
    pub up: u64,
    pub down: u64,
    pub unknown: u64,
}

/// Historique journalier de plusieurs moniteurs en une requête, par type pour écarter l'historique d'un ancien type.
pub async fn days_by_monitor(
    client: &Client,
    monitor_ids: &[Uuid],
    from: OffsetDateTime,
    to: OffsetDateTime,
    timezone: &str,
) -> Result<Vec<MonitorDay>> {
    if monitor_ids.is_empty() {
        return Ok(Vec::new());
    }

    client
        .query(
            "SELECT monitor_id, monitor_type, toString(toDate(checked_at, {tz:String})) AS day,
                countIf(outcome = 'up') AS up,
                countIf(outcome = 'down') AS down,
                countIf(outcome = 'unknown') AS unknown
            FROM monitor_checks FINAL
            WHERE monitor_id IN {monitors:Array(UUID)}
                AND checked_at >= fromUnixTimestamp64Milli({from:Int64}, 'UTC')
                AND checked_at < fromUnixTimestamp64Milli({to:Int64}, 'UTC')
                AND kind = 'periodic'
            GROUP BY monitor_id, monitor_type, day",
        )
        .param("monitors", monitor_ids.iter().map(Uuid::to_string).collect::<Vec<_>>())
        .param("from", unix_millis(from))
        .param("to", unix_millis(to))
        .param("tz", timezone)
        .fetch_all()
        .await
}

/// Les `count` derniers jours locaux, aujourd'hui compris, du plus ancien au plus récent.
pub async fn last_days(client: &Client, count: u32, timezone: &str) -> Result<Vec<String>> {
    client
        .query(
            "SELECT toString(toDate(now(), {tz:String}) - number) AS day
            FROM numbers({count:UInt32})
            ORDER BY day",
        )
        .param("tz", timezone)
        .param("count", count)
        .fetch_all()
        .await
}

#[derive(Debug, Clone, PartialEq, Row, Deserialize)]
pub struct Bucket {
    /// Début de la tranche en millisecondes Unix.
    pub start_ms: i64,
    pub average_latency_ms: Option<f64>,
    pub up: u64,
    pub down: u64,
}

/// Latence moyenne par tranche ; une tranche sans contrôle est absente, jamais mise à zéro.
pub async fn latency_buckets(
    client: &Client,
    period: &Period,
    monitor_type: &str,
    bucket_seconds: u32,
) -> Result<Vec<Bucket>> {
    let sql =
        "SELECT toUnixTimestamp64Milli(toDateTime64(toStartOfInterval(checked_at, toIntervalSecond({bucket:UInt32})), 3, 'UTC')) AS start_ms,
            avgIf(latency_ms, outcome = 'up') AS average_latency_ms,
            countIf(outcome = 'up') AS up,
            countIf(outcome = 'down') AS down
        FROM monitor_checks FINAL
        WHERE __PERIOD__ AND kind = 'periodic'
        GROUP BY start_ms
        ORDER BY start_ms";

    scoped(client, sql, period, monitor_type)
        .param("bucket", bucket_seconds)
        .fetch_all()
        .await
}

#[derive(Debug, Clone, PartialEq, Eq, Row, Deserialize)]
pub struct MonitorCounts {
    #[serde(with = "clickhouse::serde::uuid")]
    pub monitor_id: Uuid,
    pub monitor_type: String,
    pub valid: u64,
    pub up: u64,
}

/// Disponibilité de plusieurs moniteurs en une requête, par type pour écarter l'historique d'un ancien type.
pub async fn counts_by_monitor(
    client: &Client,
    monitor_ids: &[Uuid],
    from: OffsetDateTime,
    to: OffsetDateTime,
) -> Result<Vec<MonitorCounts>> {
    if monitor_ids.is_empty() {
        return Ok(Vec::new());
    }

    client
        .query(
            "SELECT monitor_id, monitor_type,
                countIf(outcome != 'unknown') AS valid,
                countIf(outcome = 'up') AS up
            FROM monitor_checks FINAL
            WHERE monitor_id IN {monitors:Array(UUID)}
                AND checked_at >= fromUnixTimestamp64Milli({from:Int64}, 'UTC')
                AND checked_at < fromUnixTimestamp64Milli({to:Int64}, 'UTC')
                AND kind = 'periodic'
            GROUP BY monitor_id, monitor_type",
        )
        .param("monitors", monitor_ids.iter().map(Uuid::to_string).collect::<Vec<_>>())
        .param("from", unix_millis(from))
        .param("to", unix_millis(to))
        .fetch_all()
        .await
}

#[derive(Debug, Clone, PartialEq, Row, Deserialize)]
pub struct MonitorLatency {
    #[serde(with = "clickhouse::serde::uuid")]
    pub monitor_id: Uuid,
    pub monitor_type: String,
    pub average_ms: f64,
}

/// Temps de réponse moyen des contrôles périodiques réussis de plusieurs moniteurs, en une requête.
pub async fn average_latency_by_monitor(
    client: &Client,
    monitor_ids: &[Uuid],
    from: OffsetDateTime,
    to: OffsetDateTime,
) -> Result<Vec<MonitorLatency>> {
    if monitor_ids.is_empty() {
        return Ok(Vec::new());
    }

    client
        .query(
            "SELECT monitor_id, monitor_type, avg(assumeNotNull(latency_ms)) AS average_ms
            FROM monitor_checks FINAL
            WHERE monitor_id IN {monitors:Array(UUID)}
                AND checked_at >= fromUnixTimestamp64Milli({from:Int64}, 'UTC')
                AND checked_at < fromUnixTimestamp64Milli({to:Int64}, 'UTC')
                AND kind = 'periodic' AND outcome = 'up' AND latency_ms IS NOT NULL
            GROUP BY monitor_id, monitor_type",
        )
        .param("monitors", monitor_ids.iter().map(Uuid::to_string).collect::<Vec<_>>())
        .param("from", unix_millis(from))
        .param("to", unix_millis(to))
        .fetch_all()
        .await
}

/// Derniers contrôles d'un moniteur, tous types confondus, du plus récent au plus ancien.
pub async fn recent(client: &Client, monitor_id: Uuid, limit: u64, offset: u64) -> Result<Vec<CheckRow>> {
    client
        .query(
            "SELECT ?fields FROM monitor_checks FINAL
            WHERE monitor_id = {monitor:UUID}
            ORDER BY checked_at DESC, check_id
            LIMIT {limit:UInt64} OFFSET {offset:UInt64}",
        )
        .param("monitor", monitor_id)
        .param("limit", limit)
        .param("offset", offset)
        .fetch_all()
        .await
}

pub async fn count_checks(client: &Client, monitor_id: Uuid) -> Result<u64> {
    client
        .query("SELECT count() FROM monitor_checks FINAL WHERE monitor_id = {monitor:UUID}")
        .param("monitor", monitor_id)
        .fetch_one()
        .await
}

pub fn unix_millis(at: OffsetDateTime) -> i64 {
    (at.unix_timestamp_nanos() / 1_000_000) as i64
}
