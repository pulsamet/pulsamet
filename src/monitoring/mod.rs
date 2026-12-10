//! Surveillance de disponibilité : planification durable, sondes, états, incidents et alertes.

pub mod alert_context;
pub mod certificates;
pub mod digest;
pub mod discord;
pub mod domains;
pub mod export;
pub mod form;
pub mod format;
pub mod heartbeat;
pub mod impact;
pub mod imports;
pub mod maintenance;
pub mod notifications;
pub mod scheduler;
pub mod site_alerts;
pub mod state;
pub mod stats;

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use laravel::config::Section;
use laravel::container::Inject;
use laravel::task;
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use pulsamet_monitoring::ProbeOptions;
use time::OffsetDateTime;

use crate::config::monitoring::Monitoring;
use crate::models::Monitor;
use crate::services::clickhouse::Clickhouse;

pub fn probe_options(monitor: &Monitor, settings: &Monitoring) -> ProbeOptions {
    let timeout = Duration::from_millis(u64::try_from(monitor.timeout_ms).unwrap_or(10_000));

    ProbeOptions::new(timeout, settings.network_policy())
}

pub fn to_time_date(date: Date) -> laravel::Result<time::Date> {
    let month = time::Month::try_from(date.month().cast_unsigned())
        .map_err(|error| laravel::Error::msg(format!("Invalid month: {error}")))?;

    time::Date::from_calendar_date(i32::from(date.year()), month, date.day().cast_unsigned())
        .map_err(|error| laravel::Error::msg(format!("Date out of range: {error}")))
}

pub fn to_offset(at: Timestamp) -> OffsetDateTime {
    OffsetDateTime::from_unix_timestamp_nanos(at.as_nanosecond()).unwrap_or(OffsetDateTime::UNIX_EPOCH)
}

pub fn from_millis(millis: i64) -> Timestamp {
    Timestamp::from_millisecond(millis).unwrap_or(Timestamp::UNIX_EPOCH)
}

pub fn millis(at: Timestamp) -> i64 {
    at.as_millisecond()
}

pub fn now() -> Timestamp {
    laravel::now().timestamp()
}

static IN_FLIGHT: AtomicUsize = AtomicUsize::new(0);

/// Tâche de fond du worker : planifie les échéances, réserve les travaux dus et lance les
/// vérifications sans attendre leur fin, dans la limite de la concurrence configurée.
pub async fn dispatch(settings: Section<Monitoring>) -> laravel::Result<()> {
    let now = now();
    scheduler::resume_expired(now).await?;
    scheduler::plan_due(now).await?;

    let available = settings.concurrency.saturating_sub(IN_FLIGHT.load(Ordering::Acquire));
    if available == 0 {
        return Ok(());
    }

    let settings = Arc::new(settings.clone());
    for job in scheduler::claim(i64::try_from(available).unwrap_or(0), now).await? {
        IN_FLIGHT.fetch_add(1, Ordering::AcqRel);
        let settings = Arc::clone(&settings);
        task::background(async move {
            let outcome = scheduler::run(job, &settings).await;
            IN_FLIGHT.fetch_sub(1, Ordering::AcqRel);
            outcome
        })?;
    }

    Ok(())
}

/// Tâche de fond du worker : recopie les résultats vers ClickHouse.
pub async fn export_checks(clickhouse: Inject<Clickhouse>, settings: Section<Monitoring>) -> laravel::Result<()> {
    while export::flush(&clickhouse, &settings.probe_id).await? == export::BATCH_SIZE as usize {}

    Ok(())
}

/// Tâche de fond du worker : alertes en attente et pannes qui survivent à une maintenance.
pub async fn notify(settings: Section<Monitoring>) -> laravel::Result<()> {
    maintenance::release_held_alerts().await?;
    notifications::deliver_due(&settings, 50).await?;

    Ok(())
}

/// Tâche planifiée : supprime l'historique au-delà de la rétention configurée.
pub async fn purge(clickhouse: Inject<Clickhouse>, settings: Section<Monitoring>) -> laravel::Result<()> {
    purge_history(&clickhouse, settings.retention_days).await
}

pub async fn purge_history(clickhouse: &Clickhouse, retention_days: u32) -> laravel::Result<()> {
    export::prune_jobs().await?;
    imports::purge_expired().await?;
    if retention_days == 0 {
        return Ok(());
    }

    let cutoff = now() - laravel::time::ToSpan::hours(24 * i64::from(retention_days));
    pulsamet_monitoring::store::delete_checks_before(clickhouse.client(), to_offset(cutoff)).await?;

    Ok(())
}
