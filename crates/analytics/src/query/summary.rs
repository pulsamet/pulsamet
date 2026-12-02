use super::{Scope, scoped};
use crate::error::Result;
use clickhouse::{Client, Row};
use serde::Deserialize;

#[derive(Debug, Clone, PartialEq)]
pub struct Summary {
    pub unique_visitors: u64,
    /// Vrai quand la période couvre plusieurs jours : la clé visiteur change chaque jour,
    /// le total est alors la somme des visiteurs uniques journaliers.
    pub unique_visitors_is_daily_sum: bool,
    pub visits: u64,
    pub pageviews: u64,
    /// Pourcentage entre 0 et 100.
    pub bounce_rate: f64,
    pub avg_visit_duration_seconds: f64,
}

#[derive(Row, Deserialize)]
struct SummaryRow {
    unique_visitors: u64,
    visits: u64,
    pageviews: u64,
    bounces: u64,
    avg_duration: f64,
}

const SQL: &str = "
SELECT
    uniqExact(visitor_key) AS unique_visitors,
    count() AS visits,
    sum(visit_pageviews) AS pageviews,
    countIf(visit_pageviews = 1 AND engagements = 0) AS bounces,
    ifNotFinite(avg(duration_seconds), 0) AS avg_duration
FROM (
    SELECT
        any(visitor_key) AS visitor_key,
        countIf(type = 'pageview') AS visit_pageviews,
        countIf(type = 'custom' AND has({engagement:Array(String)}, name)) AS engagements,
        (toUnixTimestamp64Milli(max(occurred_at)) - toUnixTimestamp64Milli(min(occurred_at))) / 1000 AS duration_seconds
    FROM events FINAL
    WHERE __SCOPE__
    GROUP BY visit_id
)";

pub async fn summary(client: &Client, scope: &Scope) -> Result<Summary> {
    let row: SummaryRow = scoped(client, SQL, scope)?.fetch_one().await?;
    let bounce_rate = if row.visits == 0 {
        0.0
    } else {
        row.bounces as f64 * 100.0 / row.visits as f64
    };
    Ok(Summary {
        unique_visitors: row.unique_visitors,
        unique_visitors_is_daily_sum: !scope.range.is_single_day(),
        visits: row.visits,
        pageviews: row.pageviews,
        bounce_rate,
        avg_visit_duration_seconds: row.avg_duration,
    })
}
