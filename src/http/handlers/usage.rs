use laravel::auth::Authenticated;
use laravel::container::Inject;
use laravel::db;
use laravel::inertia::{self, Page, props};
use serde_json::{Value, json};

use crate::http::dashboard;
use crate::models::{ProcessUsage, User};
use crate::monitoring::{SCHEDULER, SERVER, WORKER};
use crate::services::clickhouse::Clickhouse;

pub async fn show(Authenticated(user): Authenticated<User>, clickhouse: Inject<Clickhouse>) -> laravel::Result<Page> {
    if !user.is_admin {
        return Err(laravel::abort(403));
    }

    let usages = ProcessUsage::query().get().await?;
    let processes: Vec<Value> = [SERVER, WORKER, SCHEDULER]
        .into_iter()
        .map(|process| {
            let usage = usages.iter().find(|usage| usage.process == process);

            json!({
                "process": process,
                "memoryBytes": usage.map(|usage| usage.memory_bytes),
                "cpuPercent": usage.map(|usage| usage.cpu_percent),
                "recordedAt": usage.map(|usage| usage.recorded_at.as_millisecond()),
            })
        })
        .collect();

    let database_bytes = db::query!("SELECT pg_database_size(current_database())")
        .scalar::<i64>()
        .await?
        .unwrap_or(0);
    let pending_events = db::query!("SELECT COUNT(*) FROM event_buffer WHERE flushed_at IS NULL")
        .scalar::<i64>()
        .await?
        .unwrap_or(0);

    let analytics = dashboard::resolve(
        pulsamet_analytics::server_usage(clickhouse.client())
            .await
            .map(|usage| {
                json!({
                    "memoryBytes": usage.memory_bytes,
                    "cpuPercent": usage.cpu_percent,
                    "diskBytes": usage.disk_bytes,
                    "events": usage.events,
                    "uptimeSeconds": usage.uptime_seconds,
                })
            }),
    );

    Ok(inertia::render(
        "Usage",
        props! {
            checkedAt => laravel::now().timestamp().as_millisecond(),
            processes,
            postgres => json!({ "databaseBytes": database_bytes, "pendingEvents": pending_events }),
            clickhouse => analytics,
        },
    ))
}
