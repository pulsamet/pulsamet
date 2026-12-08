use laravel::auth::Authenticated;
use laravel::prelude::*;
use serde_json::{Value, json};

use crate::http::handlers::monitors::incident_json;
use crate::models::{Monitor, MonitorIncident, MonitorPolicy, User};

pub async fn index(Authenticated(user): Authenticated<User>, monitor: Monitor) -> laravel::Result<Json<Value>> {
    user.authorize(MonitorPolicy::view, &monitor).await?;

    let incidents = MonitorIncident::query()
        .filter(MonitorIncident::monitor_id.eq(monitor.id))
        .order_by(MonitorIncident::first_failure_at.desc())
        .limit(200)
        .get()
        .await?;

    Ok(Json(
        json!({ "data": incidents.iter().map(incident_json).collect::<Vec<_>>() }),
    ))
}
