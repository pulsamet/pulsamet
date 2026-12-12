use laravel::auth::Authenticated;
use laravel::container::Inject;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::str::Uuid;
use pulsamet_analytics::query::{self, Scope, Visit, VisitEvent};
use serde_json::{Value, json};

use crate::http::dashboard::{self, Dashboard, DashboardQuery};
use crate::models::{Site, SitePolicy, User};
use crate::services::clickhouse::Clickhouse;

const PER_PAGE: u64 = 50;

pub async fn index(
    Authenticated(user): Authenticated<User>,
    site: Site,
    Query(params): Query<DashboardQuery>,
    clickhouse: Inject<Clickhouse>,
) -> laravel::Result<Page> {
    user.authorize(SitePolicy::view, &site).await?;

    let dashboard = Dashboard::new(&site, params)?;
    let scope = dashboard.scope.clone();
    let offset = dashboard.offset;
    let include_instant = dashboard.include_instant;

    Ok(inertia::render(
        "Dashboard/Sessions",
        props! {
            site => dashboard.site(),
            period => dashboard.period(),
            filters => dashboard.filters(),
            stats => inertia::defer(async move || list(&clickhouse, &scope, include_instant, offset).await),
        },
    ))
}

pub async fn show(
    Authenticated(user): Authenticated<User>,
    site: Site,
    Params((_, visit_id)): Params<(i64, String)>,
    clickhouse: Inject<Clickhouse>,
) -> laravel::Result<Page> {
    user.authorize(SitePolicy::view, &site).await?;

    let Ok(visit_id) = Uuid::parse_str(&visit_id) else {
        return Err(laravel::abort(404));
    };
    let site_id = site.id.cast_unsigned();
    let client = clickhouse.client();

    let loaded = async {
        let Some(visit) = query::visit(client, site_id, visit_id).await? else {
            return Ok(None);
        };
        let (events, same_day) = tokio::try_join!(
            query::visit_events(client, site_id, visit_id),
            query::visitor_visits(client, site_id, &visit),
        )?;

        Ok(Some(json!({
            "visit": visit_json(&visit),
            "events": events.iter().map(event_json).collect::<Vec<_>>(),
            "sameDayVisits": same_day.iter().map(visit_json).collect::<Vec<_>>(),
        })))
    };

    let journey = match loaded.await {
        Ok(Some(journey)) => journey,
        Ok(None) => return Err(laravel::abort(404)),
        Err(error) => dashboard::resolve(Err(error)),
    };

    Ok(inertia::render(
        "Dashboard/Session",
        props! {
            site => dashboard::site_props(&site),
            journey,
        },
    ))
}

async fn list(clickhouse: &Clickhouse, scope: &Scope, include_instant: bool, offset: u64) -> Value {
    let client = clickhouse.client();

    let loaded = async {
        let (mut visits, instant_count) = tokio::try_join!(
            query::visits(client, scope, include_instant, PER_PAGE + 1, offset),
            query::instant_visits_count(client, scope),
        )?;
        let has_more = visits.len() as u64 > PER_PAGE;
        visits.truncate(PER_PAGE as usize);

        Ok(json!({
            "visits": visits.iter().map(visit_json).collect::<Vec<_>>(),
            "offset": offset,
            "perPage": PER_PAGE,
            "hasMore": has_more,
            "includeInstant": include_instant,
            "instantCount": instant_count,
        }))
    };

    dashboard::resolve(loaded.await)
}

fn visit_json(visit: &Visit) -> Value {
    json!({
        "id": visit.visit_id.to_string(),
        "visitor": format!("{:016x}", visit.visitor_key)[..6].to_owned(),
        "startedAt": dashboard::millis(visit.started_at),
        "durationSeconds": (visit.ended_at - visit.started_at).whole_seconds(),
        "pageviews": visit.pageviews,
        "customEvents": visit.custom_events,
        "entryPage": visit.entry_page,
        "exitPage": visit.exit_page,
        "source": visit.source,
        "utmCampaign": visit.utm_campaign,
        "country": visit.country,
        "device": visit.device,
        "browser": visit.browser,
        "os": visit.os,
    })
}

fn event_json(event: &VisitEvent) -> Value {
    json!({
        "occurredAt": dashboard::millis(event.occurred_at),
        "kind": event.kind,
        "name": event.name,
        "path": event.path,
        "query": event.query,
        "props": event.props.iter().map(|(key, value)| json!({ "key": key, "value": value })).collect::<Vec<_>>(),
    })
}
