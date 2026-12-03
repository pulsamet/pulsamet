use laravel::auth::Authenticated;
use laravel::container::Inject;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use pulsamet_analytics::query::{self, Dimension, Scope};
use serde_json::{Value, json};

use crate::http::dashboard::{self, Dashboard, DashboardQuery};
use crate::models::{Site, SitePolicy, User};
use crate::services::clickhouse::Clickhouse;

const LIST_LIMIT: u64 = 50;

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
        "Dashboard/Acquisition",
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
        let (sources, utm_sources, utm_mediums, utm_campaigns, utm_terms, utm_contents) = tokio::try_join!(
            query::breakdown(client, scope, Dimension::Source, LIST_LIMIT),
            query::breakdown(client, scope, Dimension::UtmSource, LIST_LIMIT),
            query::breakdown(client, scope, Dimension::UtmMedium, LIST_LIMIT),
            query::breakdown(client, scope, Dimension::UtmCampaign, LIST_LIMIT),
            query::breakdown(client, scope, Dimension::UtmTerm, LIST_LIMIT),
            query::breakdown(client, scope, Dimension::UtmContent, LIST_LIMIT),
        )?;

        Ok(json!({
            "sources": dashboard::ranked_json(&sources),
            "utmSources": dashboard::ranked_json(&utm_sources),
            "utmMediums": dashboard::ranked_json(&utm_mediums),
            "utmCampaigns": dashboard::ranked_json(&utm_campaigns),
            "utmTerms": dashboard::ranked_json(&utm_terms),
            "utmContents": dashboard::ranked_json(&utm_contents),
        }))
    };

    dashboard::resolve(loaded.await)
}
