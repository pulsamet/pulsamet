mod bots;
mod buffer;
mod flush;
mod salts;

use laravel::config::Section;
use laravel::container::Inject;
use laravel::db;
use laravel::time::ToSpan;

pub use bots::record_bot;
pub use buffer::record;
pub use flush::{BATCH_SIZE, flush};
pub use salts::current_salt;

use crate::backups;
use crate::config::pulsamet::Pulsamet;
use crate::services::clickhouse::Clickhouse;

/// Envoie le tampon vers ClickHouse. Pendant une restauration, le tampon est remplacé : il ne doit
/// pas être vidé.
pub async fn flush_buffer(clickhouse: Inject<Clickhouse>, settings: Section<Pulsamet>) -> laravel::Result<()> {
    if backups::restoring(&settings).await {
        return Ok(());
    }
    flush(&clickhouse).await?;

    Ok(())
}

/// Drops the bookkeeping that only matters for a short time: deduplication rows, rotated salts and stale visits.
pub async fn prune() -> laravel::Result<()> {
    let dedup_horizon = laravel::now().checked_sub(24.hours())?.timestamp();
    let stale_visits = laravel::now().checked_sub(2.days())?.timestamp();
    let oldest_salt = laravel::time::today().checked_sub(1.day())?;

    db::query!("DELETE FROM event_buffer WHERE flushed_at < {dedup_horizon}")
        .delete()
        .await?;
    db::query!("DELETE FROM visitor_states WHERE last_seen_at < {stale_visits}")
        .delete()
        .await?;
    db::query!("DELETE FROM visitor_salts WHERE day < {oldest_salt}")
        .delete()
        .await?;

    Ok(())
}

pub async fn purge_expired(clickhouse: &Clickhouse, retention_days: u32) -> laravel::Result<()> {
    if retention_days == 0 {
        return Ok(());
    }

    let cutoff = laravel::now()
        .checked_sub(i64::from(retention_days).days())?
        .timestamp();
    pulsamet_analytics::delete_events_before(clickhouse.client(), to_offset_date_time(cutoff)?).await?;
    db::query!("DELETE FROM bot_hits WHERE occurred_at < {cutoff}")
        .delete()
        .await?;

    Ok(())
}

pub(crate) fn to_offset_date_time(timestamp: laravel::time::Timestamp) -> laravel::Result<time::OffsetDateTime> {
    time::OffsetDateTime::from_unix_timestamp_nanos(timestamp.as_nanosecond())
        .map_err(|error| laravel::Error::msg(format!("Timestamp out of range: {error}")))
}
