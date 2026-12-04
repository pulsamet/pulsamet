mod analytics;
mod start;
mod users;

use laravel::config::Section;
use laravel::container::Inject;
use laravel::schedule::{self, Schedule};

use crate::backups;
use crate::config::pulsamet::Pulsamet;
use crate::ingestion;
use crate::monitoring;
use crate::services::clickhouse::Clickhouse;

#[schedule::tasks]
fn schedule(schedule: &mut Schedule) {
    schedule.use_cache("database");

    schedule
        .call(flush_events)
        .name("events-flush")
        .every_second()
        .without_overlapping_for(laravel::time::ToSpan::minutes(5));

    schedule
        .call(monitoring::record_scheduler)
        .name("scheduler-usage")
        .every_thirty_seconds();

    schedule
        .call(ingestion::prune)
        .name("ingestion-prune")
        .hourly()
        .on_one_runner();

    schedule
        .call(schedule_backups)
        .name("backups-schedule")
        .every_minute()
        .on_one_runner();

    schedule
        .call(purge_expired_events)
        .name("events-purge")
        .daily()
        .on_one_runner();
}

/// Pendant une restauration, le tampon d'événements est remplacé : il ne doit pas être vidé.
async fn flush_events(clickhouse: Inject<Clickhouse>, settings: Section<Pulsamet>) -> laravel::Result<()> {
    if backups::restoring(&settings).await {
        return Ok(());
    }
    ingestion::flush(&clickhouse).await?;

    Ok(())
}

async fn purge_expired_events(clickhouse: Inject<Clickhouse>, settings: Section<Pulsamet>) -> laravel::Result<()> {
    ingestion::purge_expired(&clickhouse, settings.retention_days).await
}

async fn schedule_backups(settings: Section<Pulsamet>) -> laravel::Result<()> {
    backups::run_schedule(&settings).await
}
