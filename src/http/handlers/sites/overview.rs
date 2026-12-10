use laravel::auth::Authenticated;
use laravel::container::Inject;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::time::civil::Date;
use pulsamet_analytics::query::{self, Dimension, Interval, PageList, Scope};
use serde_json::{Value, json};

use crate::cloudflare::{self, stats};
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
    let cloudflare = cloudflare::state(site.id).await?.map(|_| Cloudflare {
        site_id: site.id,
        timezone: site.timezone.clone(),
        from: dashboard.from,
        to: dashboard.to,
        unfiltered: dashboard
            .filters()
            .as_object()
            .is_some_and(|filters| filters.values().all(Value::is_null)),
    });

    Ok(inertia::render(
        "Dashboard/Overview",
        props! {
            site => dashboard.site(),
            period => dashboard.period(),
            filters => dashboard.filters(),
            downMonitors => dashboard::down_monitors(&site).await?,
            outages => dashboard::outages(&site, dashboard.from, dashboard.to).await?,
            maintenance => dashboard::maintenance_windows(&site, dashboard.from, dashboard.to).await?,
            stats => inertia::defer(async move || stats(&clickhouse, &scope, &previous, interval, cloudflare.as_ref()).await),
        },
    ))
}

struct Cloudflare {
    site_id: i64,
    timezone: String,
    from: Date,
    to: Date,
    unfiltered: bool,
}

async fn stats(
    clickhouse: &Clickhouse,
    scope: &Scope,
    previous: &Scope,
    interval: Interval,
    cloudflare: Option<&Cloudflare>,
) -> Value {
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

        let cloudflare = match cloudflare {
            Some(site) => cloudflare_overlay(clickhouse, site, scope, current.visits).await,
            None => Value::Null,
        };

        Ok(json!({
            "cloudflare": cloudflare,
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

/// Un échec Cloudflare ne doit pas priver la page de ses statistiques Pulsamet.
async fn cloudflare_overlay(clickhouse: &Clickhouse, site: &Cloudflare, scope: &Scope, visits: u64) -> Value {
    let loaded = async {
        let errors = stats::errors(clickhouse, site.site_id, &site.timezone, site.from, site.to).await?;
        let coverage = if site.unfiltered {
            stats::coverage(
                clickhouse,
                site.site_id,
                &site.timezone,
                site.from,
                site.to,
                scope,
                visits,
            )
            .await?
        } else {
            Value::Null
        };

        Ok::<Value, laravel::Error>(json!({ "errors": errors, "coverage": coverage }))
    };

    loaded.await.unwrap_or_else(|error| {
        tracing::warn!(%error, "Cloudflare overlay failed");

        Value::Null
    })
}
