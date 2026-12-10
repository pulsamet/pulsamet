use laravel::auth::Authenticated;
use laravel::container::Inject;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::time::civil::Date;
use pulsamet_analytics::query::Scope;
use serde_json::{Value, json};

use crate::cloudflare::{self, stats};
use crate::http::dashboard::{self, Dashboard, DashboardQuery};
use crate::models::{Site, SitePolicy, User};
use crate::services::clickhouse::Clickhouse;

pub async fn show(
    Authenticated(user): Authenticated<User>,
    site: Site,
    Query(params): Query<DashboardQuery>,
    clickhouse: Inject<Clickhouse>,
) -> laravel::Result<Page> {
    user.authorize(SitePolicy::view, &site).await?;

    let integration = cloudflare::state(site.id).await?;
    let dashboard = Dashboard::new(&site, params)?;
    let (site_id, timezone, from, to) = (site.id, site.timezone.clone(), dashboard.from, dashboard.to);
    let scope = dashboard.scope.clone();
    let connected = integration.is_some();

    let monitors = dashboard::site_monitors(&site).await?;

    Ok(inertia::render(
        "Dashboard/Cloudflare",
        props! {
            site => dashboard.site(),
            period => dashboard.period(),
            integration => integration,
            outages => dashboard::outages(&site, &monitors, from, to).await?,
            maintenance => dashboard::maintenance_windows(&site, &monitors, from, to).await?,
            stats => inertia::defer(async move || {
                if !connected {
                    return Value::Null;
                }

                statistics(&clickhouse, site_id, &timezone, from, to, &scope).await
            }),
        },
    ))
}

async fn statistics(
    clickhouse: &Clickhouse,
    site_id: i64,
    timezone: &str,
    from: Date,
    to: Date,
    scope: &Scope,
) -> Value {
    stats::stats(clickhouse, site_id, timezone, from, to, scope)
        .await
        .unwrap_or_else(|error| {
            tracing::warn!(%error, "Cloudflare statistics failed");

            json!({ "unavailable": true })
        })
}
