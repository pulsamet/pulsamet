use laravel::auth::Authenticated;
use laravel::container::Inject;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use pulsamet_analytics::query::{self, Dimension, Scope};
use serde_json::{Value, json};

use crate::http::dashboard::{self, Dashboard, DashboardQuery};
use crate::models::{Site, SitePolicy, User};
use crate::services::clickhouse::Clickhouse;

const LIST_LIMIT: u64 = 25;

pub async fn show(
    Authenticated(user): Authenticated<User>,
    site: Site,
    Query(params): Query<DashboardQuery>,
    clickhouse: Inject<Clickhouse>,
) -> laravel::Result<Page> {
    user.authorize(SitePolicy::view, &site).await?;

    let dashboard = Dashboard::new(&site, params)?;
    let scope = dashboard.scope.clone();

    Ok(inertia::render(
        "Dashboard/Audience",
        props! {
            site => dashboard.site(),
            period => dashboard.period(),
            filters => dashboard.filters(),
            stats => inertia::defer(async move || stats(&clickhouse, &scope).await),
        },
    ))
}

async fn stats(clickhouse: &Clickhouse, scope: &Scope) -> Value {
    let client = clickhouse.client();

    let loaded = async {
        let (browsers, browser_versions, systems, devices, countries, languages) = tokio::try_join!(
            query::breakdown(client, scope, Dimension::Browser, LIST_LIMIT),
            query::breakdown(client, scope, Dimension::BrowserVersion, LIST_LIMIT),
            query::breakdown(client, scope, Dimension::Os, LIST_LIMIT),
            query::breakdown(client, scope, Dimension::Device, LIST_LIMIT),
            query::breakdown(client, scope, Dimension::Country, LIST_LIMIT),
            query::breakdown(client, scope, Dimension::Language, LIST_LIMIT),
        )?;

        Ok(json!({
            "browsers": dashboard::ranked_json(&browsers),
            "browserVersions": dashboard::ranked_json(&browser_versions),
            "systems": dashboard::ranked_json(&systems),
            "devices": dashboard::ranked_json(&devices),
            "countries": dashboard::ranked_json(&countries),
            "languages": dashboard::ranked_json(&languages),
        }))
    };

    dashboard::resolve(loaded.await)
}
