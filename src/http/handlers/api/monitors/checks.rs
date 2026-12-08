use laravel::auth::Authenticated;
use laravel::container::Inject;
use laravel::prelude::*;
use serde_json::Value;

use crate::http::handlers::monitors::checks::{self, ChecksQuery};
use crate::models::{Monitor, MonitorPolicy, User};
use crate::services::clickhouse::Clickhouse;

pub async fn index(
    Authenticated(user): Authenticated<User>,
    monitor: Monitor,
    Query(query): Query<ChecksQuery>,
    clickhouse: Inject<Clickhouse>,
) -> laravel::Result<Json<Value>> {
    user.authorize(MonitorPolicy::view, &monitor).await?;

    Ok(Json(checks::page(&clickhouse, &monitor, query.page()).await?))
}
