use laravel::auth::Authenticated;
use laravel::container::Inject;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::str::Uuid;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::cloudflare::incident;
use crate::models::{Monitor, MonitorIncident, MonitorPolicy, User};
use crate::monitoring::impact;
use crate::services::clickhouse::Clickhouse;

#[derive(Deserialize)]
pub struct IncidentParams {
    pub incident: Uuid,
}

/// Visites potentiellement perdues pendant un incident, d'après l'historique Analytics du site.
pub async fn show(
    Authenticated(user): Authenticated<User>,
    monitor: Monitor,
    Params(IncidentParams { incident }): Params<IncidentParams>,
    clickhouse: Inject<Clickhouse>,
) -> laravel::Result<Page> {
    user.authorize(MonitorPolicy::view, &monitor).await?;
    let incident = find(&monitor, incident).await?;

    Ok(inertia::render(
        "Monitoring/Impact",
        props! {
            monitor => super::summary(&monitor, None, None).await?,
            incident => super::incident_json(&incident),
            impact => impact::for_incident(&clickhouse, &monitor, &incident).await?,
            cloudflare => inertia::defer(async move || cloudflare(&clickhouse, &monitor, &incident).await),
        },
    ))
}

async fn cloudflare(clickhouse: &Clickhouse, monitor: &Monitor, incident: &MonitorIncident) -> laravel::Result<Value> {
    Ok(match incident::for_incident(clickhouse, monitor, incident).await {
        Ok(block) => block.unwrap_or(Value::Null),
        Err(error) => {
            tracing::warn!(%error, "Cloudflare incident block failed");

            json!({ "unavailable": true })
        }
    })
}

pub async fn find(monitor: &Monitor, incident: Uuid) -> laravel::Result<MonitorIncident> {
    MonitorIncident::query()
        .filter(MonitorIncident::id.eq(incident))
        .filter(MonitorIncident::monitor_id.eq(monitor.id))
        .first()
        .await?
        .or_abort(404)
}
