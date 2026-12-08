use laravel::cache;
use laravel::container::Inject;
use laravel::db;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::str::Uuid;
use serde_json::{Value, json};

use crate::http::handlers::monitors::{availabilities, summary};
use crate::models::{Monitor, MonitorIncident, StatusAnnouncement, StatusPage};
use crate::monitoring::stats::{self, Range, Window};
use crate::monitoring::{maintenance, now};
use crate::services::clickhouse::Clickhouse;

/// Durée du cache : la page reste fraîche sans recalculer les statistiques à chaque visite.
const CACHE_SECONDS: i64 = 30;
const INCIDENT_DAYS: i64 = 14;

#[derive(db::FromRow)]
struct Entry {
    monitor_id: Uuid,
    group_name: String,
    display_name: Option<String>,
}

/// Page publique : aucun secret, aucune cible, aucun diagnostic technique.
pub async fn show(page: StatusPage, clickhouse: Inject<Clickhouse>) -> laravel::Result<Page> {
    if !page.published {
        laravel::abort!(404);
    }

    let status = cache::remember(
        &super::status_pages::cache_key(&page.slug),
        CACHE_SECONDS.seconds(),
        async || build(&page, &clickhouse).await,
    )
    .await?;

    Ok(inertia::render("Status/Show", props! { status }))
}

async fn build(page: &StatusPage, clickhouse: &Clickhouse) -> laravel::Result<Value> {
    let page_id = page.id;
    let entries: Vec<Entry> = db::query!(
        "SELECT monitor_id, group_name, display_name FROM status_page_monitors
        WHERE status_page_id = {page_id} ORDER BY position"
    )
    .select_as()
    .await?;
    let ids: Vec<Uuid> = entries.iter().map(|entry| entry.monitor_id).collect();
    let monitors = Monitor::query().filter(Monitor::id.is_in(ids.clone())).get().await?;
    let availability = availabilities(clickhouse, &monitors).await?;
    let quarter = Window::ending_now(Range::Quarter);
    let now = now();

    let mut groups: Vec<(String, Vec<Value>)> = Vec::new();
    let mut states = Vec::new();
    for entry in &entries {
        let Some(monitor) = monitors.iter().find(|monitor| monitor.id == entry.monitor_id) else {
            continue;
        };
        let (_, month) = availability.get(&monitor.id).copied().unwrap_or_default();
        let current = summary(monitor, None, None).await?;
        let state = current["displayState"].as_str().unwrap_or("unknown").to_owned();
        let days = stats::daily(clickhouse, monitor, &quarter, "UTC").await?;
        states.push(state.clone());

        let item = json!({
            "name": entry.display_name.clone().unwrap_or_else(|| monitor.name.clone()),
            "state": state,
            "availability30d": month,
            "days": days,
        });
        match groups.iter_mut().find(|(name, _)| *name == entry.group_name) {
            Some((_, items)) => items.push(item),
            None => groups.push((entry.group_name.clone(), vec![item])),
        }
    }

    let names = |monitor_id: Uuid| {
        entries
            .iter()
            .find(|entry| entry.monitor_id == monitor_id)
            .and_then(|entry| entry.display_name.clone())
            .or_else(|| {
                monitors
                    .iter()
                    .find(|monitor| monitor.id == monitor_id)
                    .map(|monitor| monitor.name.clone())
            })
            .unwrap_or_default()
    };
    let incidents: Vec<Value> = MonitorIncident::query()
        .filter(MonitorIncident::monitor_id.is_in(ids.clone()))
        .filter(MonitorIncident::first_failure_at.gt(now - (24 * INCIDENT_DAYS).hours()))
        .order_by(MonitorIncident::first_failure_at.desc())
        .get()
        .await?
        .iter()
        .map(|incident| {
            json!({
                "service": names(incident.monitor_id),
                "startedAt": incident.first_failure_at,
                "endedAt": incident.ended_at,
            })
        })
        .collect();

    let mut maintenances = Vec::new();
    for monitor_id in &ids {
        for window in maintenance::windows_for(*monitor_id).await? {
            let upcoming = maintenance::intervals(&window, now, now + (24 * 7).hours());
            if let Some(interval) = upcoming.first() {
                maintenances.push(json!({
                    "title": window.title,
                    "service": names(*monitor_id),
                    "startsAt": crate::monitoring::from_millis(interval.start),
                    "endsAt": crate::monitoring::from_millis(interval.end),
                    "inProgress": interval.start <= now.as_millisecond(),
                }));
            }
        }
    }

    let announcements: Vec<Value> = StatusAnnouncement::query()
        .filter(StatusAnnouncement::status_page_id.eq(page.id))
        .filter(StatusAnnouncement::ended_at.is_null())
        .order_by(StatusAnnouncement::published_at.desc())
        .get()
        .await?
        .iter()
        .map(|announcement| {
            json!({
                "title": announcement.title,
                "body": announcement.body,
                "kind": announcement.kind,
                "publishedAt": announcement.published_at,
            })
        })
        .collect();

    Ok(json!({
        "title": page.title,
        "description": page.description,
        "logoUrl": page.logo_url,
        "overall": overall(&states),
        "groups": groups.into_iter().map(|(name, services)| json!({ "name": name, "services": services })).collect::<Vec<_>>(),
        "incidents": incidents,
        "maintenances": maintenances,
        "announcements": announcements,
        "generatedAt": now,
    }))
}

/// État global : panne si un service est en panne, dégradé s'il est suspect, maintenance, sinon opérationnel.
fn overall(states: &[String]) -> &'static str {
    let any = |state: &str| states.iter().any(|current| current == state);

    if states.is_empty() {
        "unknown"
    } else if any("down") {
        if states.iter().all(|state| state == "down") {
            "major_outage"
        } else {
            "partial_outage"
        }
    } else if any("suspect") {
        "degraded"
    } else if any("maintenance") {
        "maintenance"
    } else if states.iter().all(|state| state == "up") {
        "operational"
    } else {
        "unknown"
    }
}
