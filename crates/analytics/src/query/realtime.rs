use crate::error::Result;
use crate::events::unix_millis;
use clickhouse::{Client, Row};
use serde::Deserialize;
use std::collections::HashMap;
use time::{Duration, OffsetDateTime};

#[derive(Debug, Clone, PartialEq, Row, Deserialize)]
pub struct RecentEvent {
    #[serde(with = "clickhouse::serde::time::datetime64::millis")]
    pub occurred_at: OffsetDateTime,
    #[serde(rename = "type")]
    pub kind: String,
    pub name: String,
    pub path: String,
    pub referrer_domain: String,
    pub country: String,
    pub device: String,
    pub browser: String,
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
            "SELECT occurred_at, type, name, path, referrer_domain, country, device, browser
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

/// Une entrée par minute, de la plus ancienne à la minute courante incluse.
pub async fn pageviews_per_minute(
    client: &Client,
    site_id: u64,
    now: OffsetDateTime,
    minutes: u32,
) -> Result<Vec<(OffsetDateTime, u64)>> {
    let current = minute_start(now);
    let first = current - Duration::minutes(i64::from(minutes.saturating_sub(1)));
    let counts: Vec<(u32, u64)> = client
        .query(
            "SELECT toUnixTimestamp(toStartOfMinute(occurred_at)) AS minute, count() AS pageviews
            FROM events FINAL
            WHERE site_id = {site_id:UInt64}
              AND type = 'pageview'
              AND occurred_at >= fromUnixTimestamp64Milli({first:Int64}, 'UTC')
              AND occurred_at <= fromUnixTimestamp64Milli({now:Int64}, 'UTC')
            GROUP BY minute",
        )
        .param("site_id", site_id)
        .param("first", unix_millis(first))
        .param("now", unix_millis(now))
        .fetch_all()
        .await?;
    let counts: HashMap<i64, u64> = counts
        .into_iter()
        .map(|(minute, count)| (i64::from(minute), count))
        .collect();

    Ok((0..minutes)
        .map(|offset| first + Duration::minutes(i64::from(offset)))
        .map(|minute| {
            let count = counts.get(&minute.unix_timestamp()).copied().unwrap_or(0);
            (minute, count)
        })
        .collect())
}

fn minute_start(at: OffsetDateTime) -> OffsetDateTime {
    let seconds = at.unix_timestamp();
    OffsetDateTime::from_unix_timestamp(seconds - seconds.rem_euclid(60))
        .expect("a minute boundary of a valid timestamp is valid")
}
