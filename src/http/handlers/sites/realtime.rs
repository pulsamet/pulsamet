use std::collections::HashMap;

use laravel::auth::Authenticated;
use laravel::container::Inject;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use pulsamet_analytics::query::{self, MinuteActivity, RecentEvent, Visit};
use serde_json::{Value, json};
use time::{Duration, OffsetDateTime};

use crate::http::dashboard::{self, millis};
use crate::ingestion::to_offset_date_time;
use crate::models::{Site, SitePolicy, User};
use crate::services::clickhouse::Clickhouse;

const MINUTES: u32 = 30;
const RECENT_EVENTS: u64 = 50;
const LISTED_VISITS: usize = 50;
// Assez de visites pour des classements fidèles sans charger une liste démesurée.
const RANKED_VISITS: u64 = 1_000;
const RANKING_SIZE: usize = 10;

pub async fn show(
    Authenticated(user): Authenticated<User>,
    site: Site,
    clickhouse: Inject<Clickhouse>,
) -> laravel::Result<Page> {
    user.authorize(SitePolicy::view, &site).await?;

    let site_id = site.id.cast_unsigned();
    let now = to_offset_date_time(laravel::now().timestamp())?;

    Ok(inertia::render(
        "Dashboard/Realtime",
        props! {
            site => dashboard::site_props(&site),
            realtime => inertia::defer(async move || realtime(&clickhouse, site_id, now).await),
        },
    ))
}

async fn realtime(clickhouse: &Clickhouse, site_id: u64, now: OffsetDateTime) -> Value {
    let client = clickhouse.client();

    let loaded = async {
        let (active, visits, per_minute, yesterday, recent) = tokio::try_join!(
            query::active_visitors(client, site_id, now),
            query::active_visits(client, site_id, now, RANKED_VISITS),
            query::activity_per_minute(client, site_id, now, MINUTES),
            query::activity_per_minute(client, site_id, now - Duration::days(1), MINUTES),
            query::recent_events(client, site_id, RECENT_EVENTS),
        )?;

        Ok(json!({
            "updatedAt": millis(now),
            "activeVisitors": active,
            "visitors": visits.iter().take(LISTED_VISITS).map(visit_json).collect::<Vec<_>>(),
            "topPages": ranking(&visits, |visit| &visit.exit_page),
            "topSources": ranking(&visits, |visit| &visit.source),
            "topCountries": ranking(&visits, |visit| &visit.country),
            "perMinute": per_minute_json(&per_minute, &yesterday),
            "recentEvents": recent.iter().map(recent_event_json).collect::<Vec<_>>(),
        }))
    };

    dashboard::resolve(loaded.await)
}

fn visit_json(visit: &Visit) -> Value {
    json!({
        "id": visit.visit_id.to_string(),
        "startedAt": millis(visit.started_at),
        "lastSeenAt": millis(visit.ended_at),
        "entryPage": visit.entry_page,
        "currentPage": visit.exit_page,
        "currentQuery": visit.exit_query,
        "source": visit.source,
        "country": visit.country,
        "device": visit.device,
        "browser": visit.browser,
        "pageviews": visit.pageviews,
    })
}

fn ranking(visits: &[Visit], value: impl Fn(&Visit) -> &String) -> Value {
    let mut counts: HashMap<&str, u64> = HashMap::new();
    for visit in visits {
        *counts.entry(value(visit).as_str()).or_default() += 1;
    }
    let mut ranked: Vec<_> = counts.into_iter().collect();
    ranked.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(b.0)));

    ranked
        .into_iter()
        .take(RANKING_SIZE)
        .map(|(value, visitors)| json!({ "value": value, "visitors": visitors }))
        .collect()
}

fn per_minute_json(minutes: &[MinuteActivity], yesterday: &[MinuteActivity]) -> Value {
    minutes
        .iter()
        .zip(yesterday)
        .map(|(minute, previous)| {
            json!({
                "minute": millis(minute.minute),
                "pageviews": minute.pageviews,
                "visitors": minute.visitors,
                "previousPageviews": previous.pageviews,
            })
        })
        .collect()
}

fn recent_event_json(event: &RecentEvent) -> Value {
    json!({
        "occurredAt": millis(event.occurred_at),
        "kind": event.kind,
        "name": event.name,
        "path": event.path,
        "query": event.query,
        "referrerDomain": event.referrer_domain,
        "country": event.country,
        "device": event.device,
        "browser": event.browser,
        "visitId": event.visit_id.to_string(),
        "fromServer": event.from_server,
    })
}
