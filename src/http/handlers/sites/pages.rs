use laravel::auth::Authenticated;
use laravel::container::Inject;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use pulsamet_analytics::query::{self, PageList, Scope};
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
        "Dashboard/Pages",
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
        let (top, entry, exit, with_query) = tokio::try_join!(
            query::pages(client, scope, PageList::Top, LIST_LIMIT),
            query::pages(client, scope, PageList::Entry, LIST_LIMIT),
            query::pages(client, scope, PageList::Exit, LIST_LIMIT),
            query::pages(client, scope, PageList::WithQuery, LIST_LIMIT),
        )?;

        Ok(json!({
            "top": dashboard::ranked_json(&top),
            "entry": dashboard::ranked_json(&entry),
            "exit": dashboard::ranked_json(&exit),
            "withQuery": dashboard::ranked_json(&with_query),
        }))
    };

    dashboard::resolve(loaded.await)
}
