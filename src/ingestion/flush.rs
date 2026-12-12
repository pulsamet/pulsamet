use std::collections::{BTreeMap, HashMap};

use laravel::db::{self, Json};
use laravel::str::Uuid;
use laravel::time::Timestamp;
use pulsamet_analytics::EventRow;
use pulsamet_collector::{Device, EventKind, NormalizedEvent};

use super::to_offset_date_time;
use crate::services::clickhouse::Clickhouse;

pub const BATCH_SIZE: i64 = 5_000;

const VISIT_TIMEOUT_SECONDS: i64 = 30 * 60;

// Any constant works: it only has to be the same for every process that flushes the buffer...
const FLUSH_LOCK_KEY: i64 = 0x0050_554c_534d_4554;

#[derive(db::FromRow)]
struct BufferedEvent {
    id: i64,
    site_id: i64,
    visitor_key: i64,
    country: String,
    payload: Json<NormalizedEvent>,
    occurred_at: Timestamp,
}

#[derive(db::FromRow, Clone)]
struct VisitorState {
    site_id: i64,
    visitor_key: i64,
    visit_id: Uuid,
    last_seen_at: Timestamp,
    referrer_domain: String,
    utm_source: String,
    utm_medium: String,
    utm_campaign: String,
    utm_term: String,
    utm_content: String,
}

/// Moves the oldest buffered events to ClickHouse, assigning each one to a visit.
///
/// Rows are only marked as flushed once ClickHouse accepted the batch, so a failure leaves them
/// in the buffer for the next run; a batch inserted twice is collapsed by the events table.
pub async fn flush(clickhouse: &Clickhouse) -> laravel::Result<usize> {
    db::transaction(async |_| {
        let lock_key = FLUSH_LOCK_KEY;
        let locked = db::query!("SELECT pg_try_advisory_xact_lock({lock_key})")
            .scalar::<bool>()
            .await?
            .unwrap_or(false);

        if !locked {
            return Ok(0);
        }

        let limit = BATCH_SIZE;
        let events = db::query!(
            "SELECT id, site_id, visitor_key, country, payload, occurred_at
            FROM event_buffer
            WHERE flushed_at IS NULL
            ORDER BY id
            LIMIT {limit}"
        )
        .select_as::<BufferedEvent>()
        .await?;

        if events.is_empty() {
            return Ok(0);
        }

        let mut states = load_states(&events).await?;
        let received_at = laravel::now().timestamp();
        let rows = events
            .iter()
            .map(|event| event_row(event, assign_visit(event, &mut states), received_at))
            .collect::<laravel::Result<Vec<_>>>()?;

        pulsamet_analytics::insert_events(clickhouse.client(), &rows).await?;

        save_states(states.into_values().collect()).await?;
        mark_flushed(&events, received_at).await?;
        touch_sites(&events).await?;

        Ok(events.len())
    })
    .await
}

async fn load_states(events: &[BufferedEvent]) -> laravel::Result<HashMap<(i64, i64), VisitorState>> {
    let mut keys: Vec<i64> = events.iter().map(|event| event.visitor_key).collect();
    keys.sort_unstable();
    keys.dedup();

    let states = db::query!(
        "SELECT site_id, visitor_key, visit_id, last_seen_at, referrer_domain,
            utm_source, utm_medium, utm_campaign, utm_term, utm_content
        FROM visitor_states
        WHERE visitor_key IN ({...keys})"
    )
    .select_as::<VisitorState>()
    .await?;

    Ok(states
        .into_iter()
        .map(|state| ((state.site_id, state.visitor_key), state))
        .collect())
}

impl VisitorState {
    /// Une arrivée par un autre référent ou une autre campagne ouvre une nouvelle visite, même
    /// moins de 30 minutes après la précédente, pour ne pas lui attribuer la provenance de l'ancienne.
    fn is_left_for(&self, payload: &NormalizedEvent) -> bool {
        let attribution = [
            &payload.referrer_domain,
            &payload.utm_source,
            &payload.utm_medium,
            &payload.utm_campaign,
            &payload.utm_term,
            &payload.utm_content,
        ];
        let current = [
            &self.referrer_domain,
            &self.utm_source,
            &self.utm_medium,
            &self.utm_campaign,
            &self.utm_term,
            &self.utm_content,
        ];

        attribution.iter().any(|value| !value.is_empty()) && attribution != current
    }
}

fn assign_visit(event: &BufferedEvent, states: &mut HashMap<(i64, i64), VisitorState>) -> VisitorState {
    let key = (event.site_id, event.visitor_key);

    if let Some(state) = states.get_mut(&key)
        && event.occurred_at.as_second() - state.last_seen_at.as_second() <= VISIT_TIMEOUT_SECONDS
        && !state.is_left_for(&event.payload)
    {
        state.last_seen_at = state.last_seen_at.max(event.occurred_at);
        return state.clone();
    }

    let payload = &event.payload;
    let state = VisitorState {
        site_id: event.site_id,
        visitor_key: event.visitor_key,
        visit_id: payload.event_id,
        last_seen_at: event.occurred_at,
        referrer_domain: payload.referrer_domain.clone(),
        utm_source: payload.utm_source.clone(),
        utm_medium: payload.utm_medium.clone(),
        utm_campaign: payload.utm_campaign.clone(),
        utm_term: payload.utm_term.clone(),
        utm_content: payload.utm_content.clone(),
    };
    states.insert(key, state.clone());

    state
}

fn event_row(event: &BufferedEvent, visit: VisitorState, received_at: Timestamp) -> laravel::Result<EventRow> {
    let payload = &event.payload;

    Ok(EventRow {
        site_id: event.site_id as u64,
        event_id: payload.event_id,
        visit_id: visit.visit_id,
        visitor_key: event.visitor_key as u64,
        occurred_at: to_offset_date_time(event.occurred_at)?,
        received_at: to_offset_date_time(received_at)?,
        kind: kind_name(payload.kind).to_owned(),
        name: payload.name.clone(),
        hostname: payload.hostname.clone(),
        path: payload.path.clone(),
        query: payload.query.clone(),
        referrer_domain: visit.referrer_domain,
        utm_source: visit.utm_source,
        utm_medium: visit.utm_medium,
        utm_campaign: visit.utm_campaign,
        utm_term: visit.utm_term,
        utm_content: visit.utm_content,
        device: device_name(payload.device).to_owned(),
        browser: payload.browser.clone(),
        browser_version: payload.browser_version.clone(),
        os: payload.os.clone(),
        country: event.country.clone(),
        language: payload.language.clone(),
        props: props(&payload.props),
        from_server: payload.from_server,
    })
}

async fn save_states(states: Vec<VisitorState>) -> laravel::Result<()> {
    db::query!(
        "INSERT INTO visitor_states (site_id, visitor_key, visit_id, last_seen_at, referrer_domain,
            utm_source, utm_medium, utm_campaign, utm_term, utm_content)
        VALUES {...states(site_id, visitor_key, visit_id, last_seen_at, referrer_domain,
            utm_source, utm_medium, utm_campaign, utm_term, utm_content)}
        ON CONFLICT (site_id, visitor_key) DO UPDATE SET
            visit_id = EXCLUDED.visit_id,
            last_seen_at = EXCLUDED.last_seen_at,
            referrer_domain = EXCLUDED.referrer_domain,
            utm_source = EXCLUDED.utm_source,
            utm_medium = EXCLUDED.utm_medium,
            utm_campaign = EXCLUDED.utm_campaign,
            utm_term = EXCLUDED.utm_term,
            utm_content = EXCLUDED.utm_content"
    )
    .insert()
    .await?;

    Ok(())
}

async fn mark_flushed(events: &[BufferedEvent], flushed_at: Timestamp) -> laravel::Result<()> {
    let ids: Vec<i64> = events.iter().map(|event| event.id).collect();

    db::query!("UPDATE event_buffer SET flushed_at = {flushed_at} WHERE id IN ({...ids})")
        .update()
        .await?;

    Ok(())
}

async fn touch_sites(events: &[BufferedEvent]) -> laravel::Result<()> {
    let mut latest: BTreeMap<i64, Timestamp> = BTreeMap::new();
    for event in events {
        let seen = latest.entry(event.site_id).or_insert(event.occurred_at);
        *seen = (*seen).max(event.occurred_at);
    }

    for (site_id, last_event_at) in latest {
        db::query!(
            "UPDATE sites SET last_event_at = GREATEST(COALESCE(last_event_at, {last_event_at}), {last_event_at})
            WHERE id = {site_id}"
        )
        .update()
        .await?;
    }

    Ok(())
}

fn kind_name(kind: EventKind) -> &'static str {
    match kind {
        EventKind::Pageview => "pageview",
        EventKind::Custom => "custom",
    }
}

fn device_name(device: Device) -> &'static str {
    match device {
        Device::Desktop => "desktop",
        Device::Mobile => "mobile",
        Device::Tablet => "tablet",
        Device::Unknown => "unknown",
    }
}

fn props(props: &BTreeMap<String, String>) -> Vec<(String, String)> {
    props.iter().map(|(key, value)| (key.clone(), value.clone())).collect()
}
