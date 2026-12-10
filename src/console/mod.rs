mod analytics;
mod start;
mod users;

use laravel::config::Section;
use laravel::container::Inject;
use laravel::schedule::{self, Schedule, Weekday};

use crate::backups;
use crate::cloudflare;
use crate::config::pulsamet::Pulsamet;
use crate::ingestion;
use crate::monitoring;
use crate::services::clickhouse::Clickhouse;
use crate::updates;
use crate::usage;

#[schedule::tasks]
fn schedule(schedule: &mut Schedule) {
    schedule.use_cache("database");

    schedule
        .call(usage::record_scheduler)
        .name("scheduler-usage")
        .every_minute();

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
        .call(check_domains)
        .name("monitoring-domains")
        .every_fifteen_minutes()
        .on_one_runner();

    schedule
        .call(cloudflare_sync)
        .name("cloudflare-sync")
        .every_minute()
        .on_one_runner();

    schedule
        .call(evaluate_site_alerts)
        .name("site-alerts")
        .every_five_minutes()
        .on_one_runner();

    schedule
        .call(monitoring::purge)
        .name("monitoring-purge")
        .hourly()
        .on_one_runner();

    schedule
        .call(monitoring::digest::send_weekly)
        .name("monitoring-digest")
        .weekly_on(Weekday::Monday, "08:00")
        .on_one_runner();

    schedule
        .call(purge_expired_events)
        .name("events-purge")
        .daily()
        .on_one_runner();

    schedule
        .call(updates::check)
        .name("updates-check")
        .daily()
        .on_one_runner();
}

async fn purge_expired_events(clickhouse: Inject<Clickhouse>, settings: Section<Pulsamet>) -> laravel::Result<()> {
    ingestion::purge_expired(&clickhouse, settings.retention_days).await?;
    cloudflare::purge_expired(&clickhouse, settings.retention_days).await
}

async fn cloudflare_sync(clickhouse: Inject<Clickhouse>, settings: Section<Pulsamet>) -> laravel::Result<()> {
    cloudflare::sync_due(&clickhouse, settings.retention_days).await?;

    Ok(())
}

async fn evaluate_site_alerts(clickhouse: Inject<Clickhouse>) -> laravel::Result<()> {
    monitoring::site_alerts::evaluate_all(&clickhouse).await
}

async fn schedule_backups(settings: Section<Pulsamet>) -> laravel::Result<()> {
    backups::run_schedule(&settings).await
}

async fn check_domains() -> laravel::Result<()> {
    monitoring::domains::check_due(20).await
}
