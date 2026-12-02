use laravel::db::{self, Json};
use pulsamet_collector::NormalizedEvent;

/// Durably stores an accepted event; a retried event with the same id is ignored.
pub async fn record(site_id: i64, event: &NormalizedEvent, visitor_key: u64, country: &str) -> laravel::Result<()> {
    let event_id = event.event_id;
    let visitor_key = visitor_key as i64;
    let payload = Json(event);
    let occurred_at = laravel::now().timestamp();

    db::query!(
        "INSERT INTO event_buffer (site_id, event_id, visitor_key, country, payload, occurred_at)
        VALUES ({site_id}, {event_id}, {visitor_key}, {country}, {payload}, {occurred_at})
        ON CONFLICT (site_id, event_id) DO NOTHING"
    )
    .insert()
    .await?;

    Ok(())
}
