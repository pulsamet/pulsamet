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
const VALUES_PER_PROPERTY: u64 = 10;
const RECENT_OCCURRENCES: u64 = 20;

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
        let (properties, occurrences) = match selected {
            Some(name) => {
                let (properties, occurrences) = tokio::try_join!(
                    query::event_properties(client, scope, name, VALUES_PER_PROPERTY),
                    query::event_occurrences(client, scope, name, RECENT_OCCURRENCES),
                )?;
                (Some(properties), Some(occurrences))
            }
            None => (None, None),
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
                        "keyOccurrences": property.key_occurrences,
                        "keyValues": property.key_values,
                    }))
                    .collect::<Vec<_>>()
            }),
            "occurrences": occurrences.map(|occurrences| {
                occurrences
                    .into_iter()
                    .map(|occurrence| json!({
                        "occurredAt": dashboard::millis(occurrence.occurred_at),
                        "path": occurrence.path,
                        "query": occurrence.query,
                        "visitId": occurrence.visit_id.to_string(),
                        "props": occurrence
                            .props
                            .into_iter()
                            .map(|(key, value)| json!({ "key": key, "value": value }))
                            .collect::<Vec<_>>(),
                    }))
                    .collect::<Vec<_>>()
            }),
        }))
    };

    dashboard::resolve(loaded.await)
}
