//! Recopie des résultats terminés vers ClickHouse.
//!
//! Les travaux terminés servent d'outbox : chacun garde son identifiant stable, recopié comme
//! `check_id`. Si l'insertion réussit mais que le marquage échoue, la recopie suivante réécrit
//! les mêmes identifiants et `ReplacingMergeTree` les dédoublonne.

use laravel::db;
use pulsamet_monitoring::CheckResult;
use pulsamet_monitoring::store::{self, CheckRow};

use crate::models::{JobStatus, Monitor, MonitorJob};
use crate::monitoring::to_offset;
use crate::services::clickhouse::Clickhouse;

pub const BATCH_SIZE: u64 = 1000;

/// Recopie un lot de résultats et renvoie leur nombre.
pub async fn flush(clickhouse: &Clickhouse, probe_id: &str) -> laravel::Result<usize> {
    let jobs = MonitorJob::query()
        .filter(MonitorJob::status.eq(JobStatus::Done) & MonitorJob::exported_at.is_null())
        .order_by(MonitorJob::finished_at)
        .limit(BATCH_SIZE)
        .get()
        .await?;
    if jobs.is_empty() {
        return Ok(0);
    }

    let monitor_ids: Vec<_> = jobs.iter().map(|job| job.monitor_id).collect();
    let monitors = Monitor::query().filter(Monitor::id.is_in(monitor_ids)).get().await?;

    let rows: Vec<CheckRow> = jobs
        .iter()
        .filter_map(|job| {
            let monitor = monitors.iter().find(|monitor| monitor.id == job.monitor_id)?;
            row(job, monitor, probe_id)
        })
        .collect();
    store::insert_checks(clickhouse.client(), &rows).await?;

    let ids: Vec<_> = jobs.iter().map(|job| job.id).collect();
    let now = crate::monitoring::now();
    db::query!("UPDATE monitor_jobs SET exported_at = {now} WHERE id IN ({...ids})")
        .update()
        .await?;

    Ok(jobs.len())
}

fn row(job: &MonitorJob, monitor: &Monitor, probe_id: &str) -> Option<CheckRow> {
    let result: CheckResult = serde_json::from_value(job.result.clone()?).ok()?;
    let checked_at = job.finished_at?;

    Some(CheckRow {
        check_id: job.id,
        monitor_id: monitor.id,
        site_id: monitor.site_id.and_then(|id| u64::try_from(id).ok()).unwrap_or(0),
        scheduled_at: to_offset(job.scheduled_at),
        checked_at: to_offset(checked_at),
        kind: job.kind.as_str().to_owned(),
        outcome: result.status.as_str().to_owned(),
        monitor_type: monitor.kind.as_str().to_owned(),
        config_version: u32::try_from(job.config_version).unwrap_or(0),
        status_code: result.status_code,
        latency_ms: result.latency_ms,
        total_duration_ms: result.total_duration_ms,
        content_match: result.content_match,
        assertion_passed: result.assertion_passed,
        error_category: result.error.map(|error| error.as_str().to_owned()).unwrap_or_default(),
        detail: result.detail.unwrap_or_default(),
        dns_records: result.dns_records,
        in_maintenance: job.in_maintenance,
        origin: "native".to_owned(),
        probe_id: probe_id.to_owned(),
    })
}

/// Supprime les travaux recopiés depuis plus d'un jour : ClickHouse garde l'historique.
pub async fn prune_jobs() -> laravel::Result<()> {
    let cutoff = crate::monitoring::now() - laravel::time::ToSpan::hours(24);
    db::query!(
        "DELETE FROM monitor_jobs WHERE (exported_at IS NOT NULL AND exported_at < {cutoff})
            OR (status = 'skipped' AND updated_at < {cutoff})"
    )
    .delete()
    .await?;

    Ok(())
}
