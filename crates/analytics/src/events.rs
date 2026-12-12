use crate::error::Result;
use clickhouse::{Client, Row};
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Row, Serialize, Deserialize)]
pub struct EventRow {
    pub site_id: u64,
    #[serde(with = "clickhouse::serde::uuid")]
    pub event_id: Uuid,
    #[serde(with = "clickhouse::serde::uuid")]
    pub visit_id: Uuid,
    pub visitor_key: u64,
    #[serde(with = "clickhouse::serde::time::datetime64::millis")]
    pub occurred_at: OffsetDateTime,
    #[serde(with = "clickhouse::serde::time::datetime64::millis")]
    pub received_at: OffsetDateTime,
    #[serde(rename = "type")]
    pub kind: String,
    pub name: String,
    pub hostname: String,
    pub path: String,
    pub query: String,
    pub referrer_domain: String,
    pub utm_source: String,
    pub utm_medium: String,
    pub utm_campaign: String,
    pub utm_term: String,
    pub utm_content: String,
    pub device: String,
    pub browser: String,
    pub browser_version: String,
    pub os: String,
    pub country: String,
    pub language: String,
    pub props: Vec<(String, String)>,
    pub from_server: bool,
}

pub async fn insert_events(client: &Client, events: &[EventRow]) -> Result<()> {
    if events.is_empty() {
        return Ok(());
    }
    let mut insert = client.insert::<EventRow>("events").await?;
    for event in events {
        insert.write(event).await?;
    }
    insert.end().await?;
    Ok(())
}

// DELETE léger : les lignes sont masquées tout de suite, sans réécrire les parties.
pub async fn delete_site_events(client: &Client, site_id: u64) -> Result<()> {
    client
        .query("DELETE FROM events WHERE site_id = {site_id:UInt64}")
        .param("site_id", site_id)
        .execute()
        .await?;
    Ok(())
}

pub async fn delete_events_before(client: &Client, cutoff: OffsetDateTime) -> Result<()> {
    client
        .query("DELETE FROM events WHERE occurred_at < fromUnixTimestamp64Milli({cutoff:Int64}, 'UTC')")
        .param("cutoff", unix_millis(cutoff))
        .execute()
        .await?;
    Ok(())
}

pub(crate) fn unix_millis(at: OffsetDateTime) -> i64 {
    (at.unix_timestamp_nanos() / 1_000_000) as i64
}
