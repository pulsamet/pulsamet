use super::{Scope, scoped};
use crate::error::Result;
use clickhouse::{Client, Row};
use serde::Deserialize;
use std::collections::HashMap;
use time::{Date, Duration};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Interval {
    Hour,
    Day,
}

#[derive(Debug, Clone, PartialEq, Row, Deserialize)]
pub struct Point {
    /// Date locale `YYYY-MM-DD`, ou heure locale `YYYY-MM-DDTHH:00:00` pour un pas horaire.
    pub bucket: String,
    pub visitors: u64,
    pub visits: u64,
    pub pageviews: u64,
}

const DAY_BUCKET: &str = "toString(toDate(occurred_at, {tz:String}))";
const HOUR_BUCKET: &str = "formatDateTime(toStartOfHour(toTimeZone(occurred_at, {tz:String})), '%Y-%m-%dT%H:00:00')";

pub async fn timeseries(client: &Client, scope: &Scope, interval: Interval) -> Result<Vec<Point>> {
    let bucket = match interval {
        Interval::Day => DAY_BUCKET,
        Interval::Hour => HOUR_BUCKET,
    };
    let sql = format!(
        "SELECT {bucket} AS bucket,
            uniqExact(visitor_key) AS visitors,
            uniqExact(visit_id) AS visits,
            countIf(type = 'pageview') AS pageviews
        FROM events FINAL
        WHERE __SCOPE__
        GROUP BY bucket"
    );
    let found: Vec<Point> = scoped(client, &sql, scope)?.fetch_all().await?;
    let mut by_bucket: HashMap<String, Point> = found.into_iter().map(|point| (point.bucket.clone(), point)).collect();

    Ok(labels(scope, interval)
        .into_iter()
        .map(|bucket| {
            by_bucket.remove(&bucket).unwrap_or(Point {
                bucket,
                visitors: 0,
                visits: 0,
                pageviews: 0,
            })
        })
        .collect())
}

fn labels(scope: &Scope, interval: Interval) -> Vec<String> {
    let days = days_between(scope.range.from, scope.range.to);
    match interval {
        Interval::Day => days.map(|day| day.to_string()).collect(),
        Interval::Hour => days
            .flat_map(|day| (0..24).map(move |hour| format!("{day}T{hour:02}:00:00")))
            .collect(),
    }
}

fn days_between(from: Date, to: Date) -> impl Iterator<Item = Date> {
    std::iter::successors(Some(from), |day| day.checked_add(Duration::days(1))).take_while(move |day| *day <= to)
}
