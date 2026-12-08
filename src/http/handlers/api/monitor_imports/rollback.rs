use laravel::auth::Authenticated;
use laravel::container::Inject;
use laravel::prelude::*;
use serde_json::{Value, json};

use crate::models::{ImportBatch, MonitoringPolicy, User};
use crate::monitoring::imports;
use crate::services::clickhouse::Clickhouse;

pub async fn store(
    Authenticated(user): Authenticated<User>,
    mut batch: ImportBatch,
    clickhouse: Inject<Clickhouse>,
) -> laravel::Result<(StatusCode, Json<Value>)> {
    user.authorize(MonitoringPolicy::manage, ()).await?;

    if !imports::rollback(&mut batch, &clickhouse).await? {
        return Ok((
            StatusCode::CONFLICT,
            Json(json!({ "message": "Cet import n'est pas annulable." })),
        ));
    }

    Ok((StatusCode::OK, Json(json!({ "data": super::detail(&batch).await? }))))
}
