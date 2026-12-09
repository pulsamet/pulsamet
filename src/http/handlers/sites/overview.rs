use laravel::auth::Authenticated;
use laravel::container::Inject;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use pulsamet_analytics::query::{self, Dimension, Interval, PageList, Scope};
use serde_json::{Value, json};

use crate::http::dashboard::{self, Dashboard, DashboardQuery};
use crate::models::{Site, SitePolicy, User};
use crate::services::clickhouse::Clickhouse;

const LIST_LIMIT: u64 = 5;

pub async fn show(
    Authenticated(user): Authenticated<User>,
    site: Site,
    Query(params): Query<DashboardQuery>,
    clickhouse: Inject<Clickhouse>,
) -> laravel::Result<Page> {
    user.authorize(SitePolicy::view, &site).await?;

    let dashboard = Dashboard::new(&site, params)?;
    let (scope, previous, interval) = (dashboard.scope.clone(), dashboard.previous.clone(), dashboard.interval);

    Ok(inertia::render(
        "Dashboard/Overview",
        props! {
            site => dashboard.site(),
            period => dashboard.period(),
            filters => dashboard.filters(),
            downMonitors => dashboard::down_monitors(&site).await?,
            outages => dashboard::outages(&site, dashboard.from, dashboard.to).await?,
            stats => inertia::defer(async move || stats(&clickhouse, &scope, &previous, interval).await),
        },
    ))
}

async fn stats(clickhouse: &Clickhouse, scope: &Scope, previous: &Scope, interval: Interval) -> Value {
    let client = clickhouse.client();

    let loaded = async {
        let (current, before, series, previous_series, pages, sources, countries, devices) = tokio::try_join!(
            query::summary(client, scope),
            query::summary(client, previous),
            query::timeseries(client, scope, interval),
            query::timeseries(client, previous, interval),
            query::pages(client, scope, PageList::Top, LIST_LIMIT),
            query::breakdown(client, scope, Dimension::Source, LIST_LIMIT),
            query::breakdown(client, scope, Dimension::Country, LIST_LIMIT),
            query::breakdown(client, scope, Dimension::Device, LIST_LIMIT),
        )?;

        Ok(json!({
            "summary": {
                "current": dashboard::summary_json(&current),
                "previous": dashboard::summary_json(&before),
            },
            "timeseries": {
                "current": dashboard::points_json(&series),
                "previous": dashboard::points_json(&previous_series),
            },
            "pages": dashboard::ranked_json(&pages),
            "sources": dashboard::ranked_json(&sources),
            "countries": dashboard::ranked_json(&countries),
            "devices": dashboard::ranked_json(&devices),
        }))
    };

    dashboard::resolve(loaded.await)
}
