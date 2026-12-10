use laravel::auth::Authenticated;
use laravel::container::Inject;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::time::civil::Date;
use pulsamet_analytics::query::{self, Dimension, Interval, PageList, Scope};
use serde_json::{Value, json};

use crate::cloudflare::connection;
use crate::cloudflare::stats::{self, Overlap};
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
    let cloudflare = connection::find(site.id).await?.map(|_| Cloudflare {
        site_id: site.id,
        timezone: site.timezone.clone(),
        from: dashboard.from,
        to: dashboard.to,
        unfiltered: dashboard
            .filters()
            .as_object()
            .is_some_and(|filters| filters.values().all(Value::is_null)),
    });

    let monitors = dashboard::site_monitors(&site).await?;

    Ok(inertia::render(
        "Dashboard/Overview",
        props! {
            site => dashboard.site(),
            period => dashboard.period(),
            filters => dashboard.filters(),
            downMonitors => dashboard::down_monitors(&monitors).await?,
            outages => dashboard::outages(&site, &monitors, dashboard.from, dashboard.to).await?,
            maintenance => dashboard::maintenance_windows(&site, &monitors, dashboard.from, dashboard.to).await?,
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

    let analytics = async {
        tokio::try_join!(
            query::summary(client, scope),
            query::summary(client, previous),
            query::timeseries(client, scope, interval),
            query::timeseries(client, previous, interval),
            query::pages(client, scope, PageList::Top, LIST_LIMIT),
            query::breakdown(client, scope, Dimension::Source, LIST_LIMIT),
            query::breakdown(client, scope, Dimension::Country, LIST_LIMIT),
            query::breakdown(client, scope, Dimension::Device, LIST_LIMIT),
        )
    };
    let (analytics, overlay) = tokio::join!(analytics, async {
        match cloudflare {
            Some(site) => Some(read_overlay(clickhouse, site).await),
            None => None,
        }
    });

    let loaded = async {
        let (current, before, series, previous_series, pages, sources, countries, devices) = analytics?;

        let cloudflare = match (cloudflare, overlay) {
            (Some(site), Some(overlay)) => cloudflare_overlay(clickhouse, site, scope, overlay, current.visits).await,
            _ => Value::Null,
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

struct Overlay {
    errors: Value,
    overlap: Option<Overlap>,
}

/// Lit ce que la couche Cloudflare peut obtenir sans attendre les visites Pulsamet.
async fn read_overlay(clickhouse: &Clickhouse, site: &Cloudflare) -> laravel::Result<Overlay> {
    let (errors, overlap) = tokio::try_join!(
        stats::errors(clickhouse, site.site_id, &site.timezone, site.from, site.to),
        async {
            if site.unfiltered {
                stats::overlap(clickhouse, site.site_id, &site.timezone, site.from, site.to).await
            } else {
                Ok(None)
            }
        },
    )?;

    Ok(Overlay { errors, overlap })
}

/// Un échec Cloudflare ne doit pas priver la page de ses statistiques Pulsamet.
async fn cloudflare_overlay(
    clickhouse: &Clickhouse,
    site: &Cloudflare,
    scope: &Scope,
    overlay: laravel::Result<Overlay>,
    visits: u64,
) -> Value {
    let loaded = async {
        let Overlay { errors, overlap } = overlay?;
        let coverage = match overlap {
            Some(overlap) => stats::coverage(clickhouse, &overlap, site.from, scope, visits).await?,
            None => Value::Null,
        };

        Ok::<Value, laravel::Error>(json!({ "errors": errors, "coverage": coverage }))
    };

    loaded.await.unwrap_or_else(|error| {
        tracing::warn!(%error, "Cloudflare overlay failed");

        Value::Null
    })
}
