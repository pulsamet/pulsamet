use laravel::auth::Authenticated;
use laravel::container::Inject;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use pulsamet_analytics::query;
use serde_json::{Value, json};
use time::OffsetDateTime;

use crate::http::dashboard;
use crate::ingestion::to_offset_date_time;
use crate::models::{Site, SitePolicy, User};
use crate::services::clickhouse::Clickhouse;

const MINUTES: u32 = 30;
const RECENT_EVENTS: u64 = 50;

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
        let (active, per_minute, recent) = tokio::try_join!(
            query::active_visitors(client, site_id, now),
            query::pageviews_per_minute(client, site_id, now, MINUTES),
            query::recent_events(client, site_id, RECENT_EVENTS),
        )?;

        Ok(json!({
            "activeVisitors": active,
            "pageviewsPerMinute": dashboard::per_minute_json(&per_minute),
            "recentEvents": dashboard::recent_events_json(&recent),
        }))
    };

    dashboard::resolve(loaded.await)
}
