use laravel::prelude::*;
use laravel::time::civil::Date;
use pulsamet_analytics::query::{CustomEvent, Filters, Interval, Point, Range, Ranked, RecentEvent, Scope, Summary};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::models::Site;

const MAX_CUSTOM_DAYS: i64 = 366;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum Period {
    Today,
    Yesterday,
    #[serde(rename = "7d")]
    SevenDays,
    #[default]
    #[serde(rename = "30d")]
    ThirtyDays,
    Month,
    LastMonth,
    #[serde(rename = "12m")]
    TwelveMonths,
    Custom,
}

impl Period {
    fn key(self) -> &'static str {
        match self {
            Self::Today => "today",
            Self::Yesterday => "yesterday",
            Self::SevenDays => "7d",
            Self::ThirtyDays => "30d",
            Self::Month => "month",
            Self::LastMonth => "last_month",
            Self::TwelveMonths => "12m",
            Self::Custom => "custom",
        }
    }
}

#[laravel::query]
pub struct DashboardQuery {
    #[default]
    period: Period,
    from: Option<Date>,
    to: Option<Date>,
    page: Option<String>,
    source: Option<String>,
    country: Option<String>,
    device: Option<String>,
    browser: Option<String>,
    browser_version: Option<String>,
    os: Option<String>,
    utm_source: Option<String>,
    utm_medium: Option<String>,
    utm_campaign: Option<String>,
    utm_term: Option<String>,
    utm_content: Option<String>,
    event: Option<String>,
    offset: Option<u64>,
    instant: Option<bool>,
}

pub struct Dashboard {
    pub scope: Scope,
    pub from: Date,
    pub to: Date,
    pub offset: u64,
    pub include_instant: bool,
    pub previous: Scope,
    pub interval: Interval,
    pub event: Option<String>,
    site: Value,
    period: Value,
    filters: Value,
}

impl Dashboard {
    pub fn new(site: &Site, query: DashboardQuery) -> laravel::Result<Self> {
        let today = laravel::now().in_tz(&site.timezone)?.date();
        let (period, from, to) = resolve_period(&query, today);

        let length = i64::from((to - from).get_days()) + 1;
        let previous_to = from.saturating_sub(1.day());
        let previous_from = previous_to.saturating_sub((length - 1).days());

        let filters = Filters {
            page: query.page,
            source: query.source,
            country: query.country,
            device: query.device,
            browser: query.browser,
            browser_version: query.browser_version,
            os: query.os,
            utm_source: query.utm_source,
            utm_medium: query.utm_medium,
            utm_campaign: query.utm_campaign,
            utm_term: query.utm_term,
            utm_content: query.utm_content,
        };
        let filters_json = json!({
            "page": filters.page,
            "source": filters.source,
            "country": filters.country,
            "device": filters.device,
            "browser": filters.browser,
            "browser_version": filters.browser_version,
            "os": filters.os,
            "utm_source": filters.utm_source,
            "utm_medium": filters.utm_medium,
            "utm_campaign": filters.utm_campaign,
            "utm_term": filters.utm_term,
            "utm_content": filters.utm_content,
        });

        let scope = |from: Date, to: Date| -> laravel::Result<Scope> {
            Ok(Scope {
                site_id: site.id.cast_unsigned(),
                range: Range {
                    from: to_time_date(from)?,
                    to: to_time_date(to)?,
                    timezone: site.timezone.clone(),
                },
                filters: filters.clone(),
                engagement_events: site.engagement_events.to_vec(),
            })
        };

        let interval = if from == to { Interval::Hour } else { Interval::Day };

        Ok(Self {
            scope: scope(from, to)?,
            from,
            to,
            previous: scope(previous_from, previous_to)?,
            interval,
            event: query.event,
            offset: query.offset.unwrap_or_default(),
            include_instant: query.instant.unwrap_or_default(),
            site: site_props(site),
            period: json!({
                "key": period.key(),
                "from": from.to_string(),
                "to": to.to_string(),
                "previousFrom": previous_from.to_string(),
                "previousTo": previous_to.to_string(),
                "interval": if interval == Interval::Hour { "hour" } else { "day" },
            }),
            filters: filters_json,
        })
    }

    pub fn site(&self) -> Value {
        self.site.clone()
    }

    pub fn period(&self) -> Value {
        self.period.clone()
    }

    pub fn filters(&self) -> Value {
        self.filters.clone()
    }
}

fn resolve_period(query: &DashboardQuery, today: Date) -> (Period, Date, Date) {
    let last_days = |days: i64| (today.saturating_sub((days - 1).days()), today);

    let (period, (from, to)) = match query.period {
        Period::Today => (Period::Today, (today, today)),
        Period::Yesterday => {
            let yesterday = today.saturating_sub(1.day());
            (Period::Yesterday, (yesterday, yesterday))
        }
        Period::SevenDays => (Period::SevenDays, last_days(7)),
        Period::ThirtyDays => (Period::ThirtyDays, last_days(30)),
        Period::Month => (Period::Month, (today.first_of_month(), today)),
        Period::LastMonth => {
            let last_day = today.first_of_month().saturating_sub(1.day());
            (Period::LastMonth, (last_day.first_of_month(), last_day))
        }
        Period::TwelveMonths => (
            Period::TwelveMonths,
            (today.first_of_month().saturating_sub(11.months()), today),
        ),
        Period::Custom => match (query.from, query.to) {
            (Some(from), Some(to)) => {
                let (from, to) = if from <= to { (from, to) } else { (to, from) };
                let earliest = to.saturating_sub((MAX_CUSTOM_DAYS - 1).days());

                (Period::Custom, (from.max(earliest), to))
            }
            _ => (Period::ThirtyDays, last_days(30)),
        },
    };

    (period, from, to)
}

fn to_time_date(date: Date) -> laravel::Result<time::Date> {
    let month = time::Month::try_from(date.month().cast_unsigned())
        .map_err(|error| laravel::Error::msg(format!("Invalid month: {error}")))?;

    time::Date::from_calendar_date(i32::from(date.year()), month, date.day().cast_unsigned())
        .map_err(|error| laravel::Error::msg(format!("Date out of range: {error}")))
}

pub fn site_props(site: &Site) -> Value {
    json!({
        "id": site.id,
        "name": site.name,
        "domain": site.domain,
        "timezone": site.timezone,
        "lastEventAt": site.last_event_at,
    })
}

/// A ClickHouse failure must not take the page down: the frontend shows an explicit unavailable state.
pub fn resolve(result: pulsamet_analytics::Result<Value>) -> Value {
    result.unwrap_or_else(|error| {
        tracing::warn!(%error, "Analytics query failed");

        json!({ "unavailable": true })
    })
}

pub fn summary_json(summary: &Summary) -> Value {
    json!({
        "uniqueVisitors": summary.unique_visitors,
        "uniqueVisitorsIsDailySum": summary.unique_visitors_is_daily_sum,
        "visits": summary.visits,
        "pageviews": summary.pageviews,
        "bounceRate": summary.bounce_rate,
        "avgVisitDurationSeconds": summary.avg_visit_duration_seconds,
    })
}

pub fn points_json(points: &[Point]) -> Value {
    points
        .iter()
        .map(|point| {
            json!({
                "bucket": point.bucket,
                "visitors": point.visitors,
                "visits": point.visits,
                "pageviews": point.pageviews,
            })
        })
        .collect()
}

pub fn ranked_json(rows: &[Ranked]) -> Value {
    rows.iter()
        .map(|row| {
            json!({
                "value": row.value,
                "visitors": row.visitors,
                "visits": row.visits,
                "pageviews": row.pageviews,
            })
        })
        .collect()
}

pub fn custom_events_json(events: &[CustomEvent]) -> Value {
    events
        .iter()
        .map(|event| {
            json!({
                "name": event.name,
                "occurrences": event.occurrences,
                "visitors": event.visitors,
            })
        })
        .collect()
}

pub fn recent_events_json(events: &[RecentEvent]) -> Value {
    events
        .iter()
        .map(|event| {
            json!({
                "occurredAt": millis(event.occurred_at),
                "kind": event.kind,
                "name": event.name,
                "path": event.path,
                "referrerDomain": event.referrer_domain,
                "country": event.country,
                "device": event.device,
                "browser": event.browser,
            })
        })
        .collect()
}

pub fn per_minute_json(minutes: &[(time::OffsetDateTime, u64)]) -> Value {
    minutes
        .iter()
        .map(|(minute, pageviews)| json!({ "minute": millis(*minute), "pageviews": pageviews }))
        .collect()
}

pub fn millis(moment: time::OffsetDateTime) -> i64 {
    i64::try_from(moment.unix_timestamp_nanos() / 1_000_000).unwrap_or_default()
}
