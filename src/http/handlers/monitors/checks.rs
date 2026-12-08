use laravel::auth::Authenticated;
use laravel::container::Inject;
use laravel::prelude::*;
use pulsamet_monitoring::store::{self, CheckRow};
use serde_json::{Value, json};

use crate::models::{Monitor, MonitorPolicy, User};
use crate::monitoring::notifications;
use crate::services::clickhouse::Clickhouse;

const PER_PAGE: u64 = 50;

#[laravel::query]
pub struct ChecksQuery {
    page: Option<u64>,
}

impl ChecksQuery {
    pub fn page(&self) -> u64 {
        self.page.unwrap_or(1).clamp(1, 10_000)
    }
}

/// Historique paginé des contrôles, du plus récent au plus ancien.
pub async fn index(
    Authenticated(user): Authenticated<User>,
    monitor: Monitor,
    Query(query): Query<ChecksQuery>,
    clickhouse: Inject<Clickhouse>,
) -> laravel::Result<Json<Value>> {
    user.authorize(MonitorPolicy::view, &monitor).await?;

    Ok(Json(page(&clickhouse, &monitor, query.page()).await?))
}

pub async fn page(clickhouse: &Clickhouse, monitor: &Monitor, page: u64) -> laravel::Result<Value> {
    let client = clickhouse.client();
    let (rows, total) = tokio::try_join!(
        store::recent(client, monitor.id, PER_PAGE, (page.max(1) - 1) * PER_PAGE),
        store::count_checks(client, monitor.id),
    )?;

    Ok(json!({
        "data": rows.iter().map(check_json).collect::<Vec<_>>(),
        "page": page.max(1),
        "perPage": PER_PAGE,
        "total": total,
    }))
}

pub fn check_json(row: &CheckRow) -> Value {
    json!({
        "id": row.check_id,
        "scheduledAt": store::unix_millis(row.scheduled_at),
        "checkedAt": store::unix_millis(row.checked_at),
        "kind": row.kind,
        "outcome": row.outcome,
        "statusCode": row.status_code,
        "latencyMs": row.latency_ms,
        "totalDurationMs": row.total_duration_ms,
        "error": notifications::category(&row.error_category).map(|category| category.label()),
        "errorCategory": (!row.error_category.is_empty()).then_some(&row.error_category),
        "detail": (!row.detail.is_empty()).then_some(&row.detail),
        "dnsRecords": row.dns_records,
        "inMaintenance": row.in_maintenance,
        "origin": row.origin,
    })
}
