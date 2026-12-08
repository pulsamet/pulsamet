use laravel::auth::Authenticated;
use laravel::prelude::*;
use laravel::rate_limit::{self, Limit};
use laravel::str::Uuid;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::models::{JobKind, JobStatus, Monitor, MonitorJob, MonitorPolicy, User};
use crate::monitoring::{domains, notifications, scheduler};

/// Lance un test manuel ; le résultat s'affiche sans modifier l'état ni les statistiques.
pub async fn store(Authenticated(user): Authenticated<User>, monitor: Monitor) -> laravel::Result<Json<Value>> {
    user.authorize(MonitorPolicy::update, &monitor).await?;

    let job = queue(&user, &monitor).await?;
    domains::queue_first_check(&monitor).await?;

    Ok(Json(json!({ "id": job.id, "status": job.status })))
}

pub async fn queue(user: &User, monitor: &Monitor) -> laravel::Result<MonitorJob> {
    rate_limit::attempt(
        &format!("monitor-test:{}:{}", monitor.id, user.id),
        Limit::per_minute(6),
    )
    .await??;

    scheduler::queue_manual_test(monitor, user).await
}

#[derive(Deserialize)]
pub struct TestParams {
    test: Uuid,
}

pub async fn show(
    Authenticated(user): Authenticated<User>,
    monitor: Monitor,
    Params(TestParams { test }): Params<TestParams>,
) -> laravel::Result<Json<Value>> {
    user.authorize(MonitorPolicy::view, &monitor).await?;

    let job = MonitorJob::query()
        .filter(MonitorJob::id.eq(test))
        .filter(MonitorJob::monitor_id.eq(monitor.id))
        .filter(MonitorJob::kind.eq(JobKind::Manual))
        .first()
        .await?
        .or_abort(404)?;

    Ok(Json(result_json(&job)))
}

pub fn result_json(job: &MonitorJob) -> Value {
    let result = job.result.as_ref().filter(|_| job.status == JobStatus::Done);

    json!({
        "id": job.id,
        "status": job.status,
        "outcome": result.and_then(|result| result.get("status")),
        "latencyMs": result.and_then(|result| result.get("latency_ms")),
        "statusCode": result.and_then(|result| result.get("status_code")),
        "error": result
            .and_then(|result| result.get("error"))
            .and_then(Value::as_str)
            .and_then(notifications::category)
            .map(|category| category.label()),
        "detail": result.and_then(|result| result.get("detail")),
        "finishedAt": job.finished_at,
    })
}
