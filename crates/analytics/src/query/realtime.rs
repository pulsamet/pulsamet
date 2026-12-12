use super::visits::{Visit, visit_columns};
use crate::error::Result;
use crate::events::unix_millis;
use clickhouse::{Client, Row};
use serde::Deserialize;
use std::collections::HashMap;
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Row, Deserialize)]
pub struct RecentEvent {
    #[serde(with = "clickhouse::serde::time::datetime64::millis")]
    pub occurred_at: OffsetDateTime,
    #[serde(rename = "type")]
    pub kind: String,
    pub name: String,
    pub path: String,
    pub query: String,
    pub referrer_domain: String,
    pub country: String,
    pub device: String,
    pub browser: String,
    #[serde(with = "clickhouse::serde::uuid")]
    pub visit_id: Uuid,
    pub from_server: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MinuteActivity {
    pub minute: OffsetDateTime,
    pub pageviews: u64,
    pub visitors: u64,
}

pub async fn active_visitors(client: &Client, site_id: u64, now: OffsetDateTime) -> Result<u64> {
    Ok(client
        .query(
            "SELECT uniqExact(visitor_key) FROM events FINAL
            WHERE site_id = {site_id:UInt64}
              AND occurred_at > fromUnixTimestamp64Milli({now:Int64}, 'UTC') - INTERVAL 5 MINUTE
              AND occurred_at <= fromUnixTimestamp64Milli({now:Int64}, 'UTC')",
        )
        .param("site_id", site_id)
        .param("now", unix_millis(now))
        .fetch_one()
        .await?)
}

pub async fn recent_events(client: &Client, site_id: u64, limit: u64) -> Result<Vec<RecentEvent>> {
    Ok(client
        .query(
            "SELECT occurred_at, type, name, path, query, referrer_domain, country, device, browser, visit_id,
                from_server
            FROM events FINAL
            WHERE site_id = {site_id:UInt64}
            ORDER BY occurred_at DESC, event_id
            LIMIT {limit:UInt64}",
        )
        .param("site_id", site_id)
        .param("limit", limit)
        .fetch_all()
        .await?)
}

/// Les visites qui ont eu un événement dans les 5 dernières minutes, décrites depuis leur début,
/// de la plus récemment active à la moins récente.
pub async fn active_visits(client: &Client, site_id: u64, now: OffsetDateTime, limit: u64) -> Result<Vec<Visit>> {
    Ok(client
        .query(&format!(
            "SELECT {columns}
            FROM events FINAL
            WHERE site_id = {{site_id:UInt64}}
              AND occurred_at > fromUnixTimestamp64Milli({{now:Int64}}, 'UTC') - INTERVAL 1 DAY
              AND occurred_at <= fromUnixTimestamp64Milli({{now:Int64}}, 'UTC')
            GROUP BY visit_id
            HAVING ended_at > fromUnixTimestamp64Milli({{now:Int64}}, 'UTC') - INTERVAL 5 MINUTE
            ORDER BY ended_at DESC, visit_id
            LIMIT {{limit:UInt64}}",
            columns = visit_columns(),
        ))
        .param("site_id", site_id)
        .param("now", unix_millis(now))
        .param("limit", limit)
        .fetch_all()
        .await?)
}

/// Une entrée par minute, de la plus ancienne à la minute courante incluse.
pub async fn activity_per_minute(
    client: &Client,
    site_id: u64,
    now: OffsetDateTime,
    minutes: u32,
) -> Result<Vec<MinuteActivity>> {
    let current = minute_start(now);
    let first = current - Duration::minutes(i64::from(minutes.saturating_sub(1)));
    let counts: Vec<(u32, u64, u64)> = client
        .query(
            "SELECT toUnixTimestamp(toStartOfMinute(occurred_at)) AS minute,
                countIf(type = 'pageview') AS pageviews,
                uniqExact(visitor_key) AS visitors
            FROM events FINAL
            WHERE site_id = {site_id:UInt64}
              AND occurred_at >= fromUnixTimestamp64Milli({first:Int64}, 'UTC')
              AND occurred_at <= fromUnixTimestamp64Milli({now:Int64}, 'UTC')
            GROUP BY minute",
        )
        .param("site_id", site_id)
        .param("first", unix_millis(first))
        .param("now", unix_millis(now))
        .fetch_all()
        .await?;
    let counts: HashMap<i64, (u64, u64)> = counts
        .into_iter()
        .map(|(minute, pageviews, visitors)| (i64::from(minute), (pageviews, visitors)))
        .collect();

    Ok((0..minutes)
        .map(|offset| first + Duration::minutes(i64::from(offset)))
        .map(|minute| {
            let (pageviews, visitors) = counts.get(&minute.unix_timestamp()).copied().unwrap_or_default();
            MinuteActivity {
                minute,
                pageviews,
                visitors,
            }
        })
        .collect())
}

fn minute_start(at: OffsetDateTime) -> OffsetDateTime {
    let seconds = at.unix_timestamp();
    OffsetDateTime::from_unix_timestamp(seconds - seconds.rem_euclid(60))
        .expect("a minute boundary of a valid timestamp is valid")
}
