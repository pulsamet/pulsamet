use laravel::auth::Authenticated;
use laravel::container::Inject;
use laravel::prelude::*;
use serde_json::{Value, json};

use crate::http::handlers::monitors::ShowQuery;
use crate::models::{Monitor, MonitorPolicy, User};
use crate::monitoring::stats::{self, Window};
use crate::services::clickhouse::Clickhouse;

pub async fn show(
    Authenticated(user): Authenticated<User>,
    monitor: Monitor,
    Query(query): Query<ShowQuery>,
    clickhouse: Inject<Clickhouse>,
) -> laravel::Result<Json<Value>> {
    user.authorize(MonitorPolicy::view, &monitor).await?;

    let window = Window::ending_now(query.range);
    let (summary, days, latency) = tokio::try_join!(
        stats::summary(&clickhouse, &monitor, &window),
        stats::daily(&clickhouse, &monitor, &window, "UTC"),
        stats::latency_series(&clickhouse, &monitor, query.range, &window),
    )?;

    Ok(Json(json!({
        "data": {
            "range": query.range.as_str(),
            "from": window.from,
            "to": window.to,
            "summary": summary,
            "days": days,
            "latency": latency,
        }
    })))
}
