use laravel::auth::Authenticated;
use laravel::container::Inject;
use laravel::prelude::*;
use serde_json::{Value, json};

use crate::http::handlers::monitors::impact::{self, IncidentParams};
use crate::models::{Monitor, MonitorPolicy, User};
use crate::services::clickhouse::Clickhouse;

pub async fn show(
    Authenticated(user): Authenticated<User>,
    monitor: Monitor,
    Params(params): Params<IncidentParams>,
    clickhouse: Inject<Clickhouse>,
) -> laravel::Result<Json<Value>> {
    user.authorize(MonitorPolicy::view, &monitor).await?;
    let incident = impact::find(&monitor, params.incident).await?;

    Ok(Json(
        json!({ "data": crate::monitoring::impact::for_incident(&clickhouse, &monitor, &incident).await? }),
    ))
}
