//! Métriques Cloudflare dans ClickHouse.
//!
//! Un créneau importé deux fois remplace l'ancien grâce à `version` ; les lectures utilisent
//! `FINAL` parce qu'une fusion ClickHouse seule ne garantit pas qu'il n'est compté qu'une fois.
//! Un créneau absent n'a pas de ligne : les séries ont des trous, pas des zéros.

use std::collections::HashMap;

use clickhouse::{Client, Row};
use serde::{Deserialize, Serialize};

pub use clickhouse::error::{Error, Result};

use crate::response::MetricRow;

const MIGRATIONS: &[(&str, &str)] = &[(
    "cloudflare_0001_create_cloudflare_metrics",
    include_str!("../migrations/0001_create_cloudflare_metrics.sql"),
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

#[derive(Debug, Clone, PartialEq, Eq, Row, Serialize, Deserialize)]
struct MetricRecord {
    site_id: u64,
    bucket: u32,
    dataset: String,
    metric: String,
    dimension: String,
    value: u64,
    estimated: bool,
    version: u64,
}

/// `version` est l'horodatage de l'import, en millisecondes : la dernière lecture d'un créneau l'emporte.
pub async fn insert_metrics(client: &Client, site_id: u64, version: u64, rows: &[MetricRow]) -> Result<()> {
    if rows.is_empty() {
        return Ok(());
    }

    let mut insert = client.insert::<MetricRecord>("cloudflare_metrics").await?;
    for row in rows {
        insert
            .write(&MetricRecord {
                site_id,
                bucket: u32::try_from(row.bucket).unwrap_or_default(),
                dataset: row.dataset.to_owned(),
                metric: row.metric.to_owned(),
                dimension: row.dimension.clone(),
                value: row.value,
                estimated: row.estimated,
                version,
            })
            .await?;
    }

    insert.end().await
}

pub async fn delete_site_metrics(client: &Client, site_id: u64) -> Result<()> {
    client
        .query("DELETE FROM cloudflare_metrics WHERE site_id = {site_id:UInt64}")
        .param("site_id", site_id)
        .execute()
        .await
}

/// Rétention : supprime les créneaux antérieurs à `cutoff` (secondes Unix).
pub async fn delete_metrics_before(client: &Client, cutoff: i64) -> Result<()> {
    client
        .query("DELETE FROM cloudflare_metrics WHERE bucket < toDateTime({cutoff:Int64}, 'UTC')")
        .param("cutoff", cutoff)
        .execute()
        .await
}

/// Total d'une métrique et d'une dimension sur une période `[from, to[` (secondes Unix).
#[derive(Debug, Clone, PartialEq, Eq, Row, Deserialize)]
pub struct Total {
    pub metric: String,
    /// Vide pour un total, sinon statut de cache, classe ou code, pays, action.
    pub dimension: String,
    #[serde(rename = "total")]
    pub value: u64,
    /// Au moins un créneau vient d'un dataset échantillonné.
    #[serde(rename = "any_estimated")]
    pub estimated: bool,
    /// Nombre de créneaux présents : absent n'est pas zéro, la couverture se déduit de ce nombre.
    #[serde(rename = "slots")]
    pub buckets: u64,
}

/// Valeur d'une métrique et d'une dimension, 0 si la ligne est absente.
pub fn value(rows: &[Total], metric: &str, dimension: &str) -> u64 {
    rows.iter()
        .find(|total| total.metric == metric && total.dimension == dimension)
        .map_or(0, |total| total.value)
}

pub async fn totals(client: &Client, site_id: u64, from: i64, to: i64) -> Result<Vec<Total>> {
    client
        .query(
            "SELECT metric, dimension, sum(value) AS total, max(estimated) AS any_estimated, uniqExact(bucket) AS slots
            FROM cloudflare_metrics FINAL
            WHERE site_id = {site_id:UInt64}
                AND bucket >= toDateTime({from:Int64}, 'UTC') AND bucket < toDateTime({to:Int64}, 'UTC')
            GROUP BY metric, dimension
            ORDER BY metric, dimension
            SETTINGS do_not_merge_across_partitions_select_final = 1",
        )
        .param("site_id", site_id)
        .param("from", from)
        .param("to", to)
        .fetch_all()
        .await
}

/// Une valeur de série, à l'instant `at` (début du créneau regroupé, secondes Unix).
#[derive(Debug, Clone, PartialEq, Eq, Row, Deserialize)]
pub struct Point {
    #[serde(rename = "slot")]
    pub at: i64,
    pub dimension: String,
    #[serde(rename = "total")]
    pub value: u64,
    #[serde(rename = "any_estimated")]
    pub estimated: bool,
}

#[derive(Debug, Row, Deserialize)]
struct SeriesRow {
    metric: String,
    #[serde(rename = "slot")]
    at: i64,
    dimension: String,
    #[serde(rename = "total")]
    value: u64,
    #[serde(rename = "any_estimated")]
    estimated: bool,
}

/// Série d'une métrique, regroupée par créneaux de `step_seconds` alignés sur l'époque Unix, une
/// ligne par créneau et par dimension. Un créneau sans donnée n'a pas de ligne. Les pays sont
/// horaires : un pas inférieur à 3600 ne les rend pas plus fins.
pub async fn series(
    client: &Client,
    site_id: u64,
    metric: &str,
    from: i64,
    to: i64,
    step_seconds: u32,
) -> Result<Vec<Point>> {
    let mut found = series_many(client, site_id, &[metric], from, to, step_seconds).await?;

    Ok(found.remove(metric).unwrap_or_default())
}

/// Plusieurs métriques d'une même période en une requête : une entrée par métrique ayant des lignes.
pub async fn series_many(
    client: &Client,
    site_id: u64,
    metrics: &[&str],
    from: i64,
    to: i64,
    step_seconds: u32,
) -> Result<HashMap<String, Vec<Point>>> {
    series_in_windows(client, site_id, metrics, &[(from, to)], step_seconds).await
}

/// Comme `series_many`, restreint à des fenêtres `[début, fin[` : évite de lire l'intervalle qui
/// les sépare.
pub async fn series_in_windows(
    client: &Client,
    site_id: u64,
    metrics: &[&str],
    windows: &[(i64, i64)],
    step_seconds: u32,
) -> Result<HashMap<String, Vec<Point>>> {
    if windows.is_empty() {
        return Ok(HashMap::new());
    }

    let within = windows
        .iter()
        .map(|(from, to)| format!("(bucket >= toDateTime({from}, 'UTC') AND bucket < toDateTime({to}, 'UTC'))"))
        .collect::<Vec<_>>()
        .join(" OR ");
    let rows: Vec<SeriesRow> = client
        .query(&format!(
            "SELECT metric, toInt64(intDiv(toUInt32(bucket), {{step:UInt32}}) * {{step:UInt32}}) AS slot,
                dimension, sum(value) AS total, max(estimated) AS any_estimated
            FROM cloudflare_metrics FINAL
            WHERE site_id = {{site_id:UInt64}} AND metric IN {{metrics:Array(String)}} AND ({within})
            GROUP BY metric, slot, dimension
            ORDER BY metric, slot, dimension
            SETTINGS do_not_merge_across_partitions_select_final = 1"
        ))
        .param("site_id", site_id)
        .param("metrics", metrics)
        .param("step", step_seconds.max(1))
        .fetch_all()
        .await?;

    let mut by_metric: HashMap<String, Vec<Point>> = HashMap::new();
    for row in rows {
        by_metric.entry(row.metric).or_default().push(Point {
            at: row.at,
            dimension: row.dimension,
            value: row.value,
            estimated: row.estimated,
        });
    }

    Ok(by_metric)
}

/// Latence de l'origine d'un créneau de 5 minutes : médiane et p95 en ms, pour `requests` requêtes
/// arrivées jusqu'à l'origine.
#[derive(Debug, Clone, PartialEq, Eq, Row, Deserialize)]
pub struct OriginLatency {
    pub at: i64,
    pub p50: u64,
    pub p95: u64,
    pub requests: u64,
}

/// Créneaux ayant au moins une requête mesurée, sur `[from, to[` (secondes Unix). Les centiles ne
/// s'additionnent pas : la lecture ne les regroupe pas, c'est à l'appelant de les pondérer.
pub async fn origin_latency(client: &Client, site_id: u64, from: i64, to: i64) -> Result<Vec<OriginLatency>> {
    client
        .query(
            "SELECT toInt64(toUInt32(bucket)) AS at,
                sumIf(value, metric = 'origin_p50') AS p50,
                sumIf(value, metric = 'origin_p95') AS p95,
                sumIf(value, metric = 'origin_requests') AS requests
            FROM cloudflare_metrics FINAL
            WHERE site_id = {site_id:UInt64} AND metric IN ('origin_p50', 'origin_p95', 'origin_requests')
                AND bucket >= toDateTime({from:Int64}, 'UTC') AND bucket < toDateTime({to:Int64}, 'UTC')
            GROUP BY bucket
            HAVING requests > 0
            ORDER BY bucket
            SETTINGS do_not_merge_across_partitions_select_final = 1",
        )
        .param("site_id", site_id)
        .param("from", from)
        .param("to", to)
        .fetch_all()
        .await
}

/// Premier et dernier créneau importés d'un site, `None` s'il n'y a rien.
#[derive(Debug, Clone, PartialEq, Eq, Row, Deserialize)]
pub struct Bounds {
    pub first: i64,
    pub last: i64,
}

pub async fn bounds(client: &Client, site_id: u64) -> Result<Option<Bounds>> {
    client
        .query(
            "SELECT toInt64(toUInt32(min(bucket))) AS first, toInt64(toUInt32(max(bucket))) AS last
            FROM cloudflare_metrics WHERE site_id = {site_id:UInt64}
            HAVING count() > 0",
        )
        .param("site_id", site_id)
        .fetch_optional()
        .await
}
