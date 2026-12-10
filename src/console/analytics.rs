use laravel::config::Section;
use laravel::console::{Console, command};
use laravel::container::Inject;

use crate::config::pulsamet::Pulsamet;
use crate::ingestion;
use crate::services::clickhouse::Clickhouse;

/// Create the ClickHouse database if needed and apply pending ClickHouse migrations.
#[command("clickhouse:migrate")]
pub async fn migrate(console: &mut Console, clickhouse: Inject<Clickhouse>) -> laravel::Result<()> {
    pulsamet_analytics::create_database(clickhouse.config()).await?;
    let mut applied = pulsamet_analytics::migrate(clickhouse.client()).await?;
    applied.extend(pulsamet_monitoring::store::migrate(clickhouse.client()).await?);
    applied.extend(pulsamet_cloudflare::migrate(clickhouse.client()).await?);

    if applied.is_empty() {
        console.info("Aucune migration ClickHouse en attente.");
    }
    for name in applied {
        console.success(format!("Migration ClickHouse appliquée : {name}"));
    }

    Ok(())
}

/// Move buffered events to ClickHouse until the buffer is empty.
#[command("events:flush")]
pub async fn flush(console: &mut Console, clickhouse: Inject<Clickhouse>) -> laravel::Result<()> {
    let mut total = 0;
    loop {
        let flushed = ingestion::flush(&clickhouse).await?;
        total += flushed;
        if flushed < ingestion::BATCH_SIZE as usize {
            break;
        }
    }

    console.info(format!("{total} événement(s) transféré(s) vers ClickHouse."));

    Ok(())
}

/// Delete events older than the configured retention period.
#[command("events:purge")]
pub async fn purge(
    console: &mut Console,
    clickhouse: Inject<Clickhouse>,
    settings: Section<Pulsamet>,
) -> laravel::Result<()> {
    if settings.retention_days == 0 {
        console.info("Rétention illimitée : aucun événement supprimé.");
        return Ok(());
    }

    ingestion::purge_expired(&clickhouse, settings.retention_days).await?;
    console.info(format!(
        "Événements de plus de {} jours supprimés.",
        settings.retention_days
    ));

    Ok(())
}
