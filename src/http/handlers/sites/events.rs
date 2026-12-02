use laravel::auth::Authenticated;
use laravel::container::Inject;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use pulsamet_analytics::query::{self, Scope};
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
    let selected = dashboard.event.clone();

    Ok(inertia::render(
        "Dashboard/Events",
        props! {
            site => dashboard.site(),
            period => dashboard.period(),
            filters => dashboard.filters(),
            event => dashboard.event.clone(),
            stats => inertia::defer(async move || stats(&clickhouse, &scope, selected.as_deref()).await),
        },
    ))
}

async fn stats(clickhouse: &Clickhouse, scope: &Scope, selected: Option<&str>) -> Value {
    let client = clickhouse.client();

    let loaded = async {
        let events = query::custom_events(client, scope, LIST_LIMIT).await?;
        let properties = match selected {
            Some(name) => Some(query::event_properties(client, scope, name, LIST_LIMIT).await?),
            None => None,
        };

        Ok(json!({
            "events": dashboard::custom_events_json(&events),
            "properties": properties.map(|properties| {
                properties
                    .into_iter()
                    .map(|property| json!({
                        "key": property.key,
                        "value": property.value,
                        "occurrences": property.occurrences,
                    }))
                    .collect::<Vec<_>>()
            }),
        }))
    };

    dashboard::resolve(loaded.await)
}
