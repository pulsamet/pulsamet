use laravel::auth::Authenticated;
use laravel::db::{self, Json};
use laravel::inertia::{self, Page, props};
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::civil::DateTime;
use laravel::validation::InvalidInput;
use serde_json::{Value, json};

use crate::models::{MaintenanceWindow, Monitor, MonitoringPolicy, User};
use crate::monitoring::{maintenance, now};

#[laravel::input]
#[validate(authorize(MonitoringPolicy::manage))]
pub struct MaintenanceInput {
    #[validate(required, max_length(255))]
    title: String,
    #[validate(max_length(2000))]
    reason: Option<String>,
    #[validate(required, one_of(["once", "weekly"]))]
    kind: String,
    #[validate(required, timezone)]
    timezone: String,
    starts_at: Option<String>,
    ends_at: Option<String>,
    #[serde(default)]
    weekdays: Vec<i8>,
    start_time: Option<String>,
    end_time: Option<String>,
    #[serde(default)]
    monitor_ids: Vec<String>,
    #[serde(default)]
    active: bool,
}

struct Schedule {
    starts_at: Option<DateTime>,
    ends_at: Option<DateTime>,
    weekdays: Vec<i8>,
    start_time: Option<String>,
    end_time: Option<String>,
    monitor_ids: Vec<Uuid>,
}

#[laravel::query]
pub struct IndexQuery {
    site: Option<i64>,
}

pub async fn index(Authenticated(user): Authenticated<User>, Query(query): Query<IndexQuery>) -> laravel::Result<Page> {
    user.authorize(MonitoringPolicy::manage, ()).await?;

    let windows = MaintenanceWindow::query()
        .order_by(MaintenanceWindow::title)
        .get()
        .await?;
    let mut rows = Vec::with_capacity(windows.len());
    for window in &windows {
        rows.push(window_json(window).await?);
    }
    let monitors: Vec<Value> = Monitor::query()
        .order_by(Monitor::name)
        .get()
        .await?
        .iter()
        .map(|monitor| {
            json!({ "id": monitor.id, "name": monitor.name, "target": monitor.display_target(), "siteId": monitor.site_id })
        })
        .collect();

    Ok(inertia::render(
        "Monitoring/Maintenance",
        props! { windows => rows, monitors, prefillSiteId => query.site },
    ))
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    Valid(input): Valid<MaintenanceInput>,
) -> laravel::Result<Redirect> {
    user.authorize(MonitoringPolicy::manage, ()).await?;

    save(&input, None).await?;

    Ok(redirect!(index).with("status", "La fenêtre de maintenance a été créée."))
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    window: MaintenanceWindow,
    request: Request,
) -> laravel::Result<Redirect> {
    user.authorize(MonitoringPolicy::manage, ()).await?;

    let input: MaintenanceInput = request.validate().await?;
    save(&input, Some(window)).await?;

    Ok(Redirect::back().with("status", "La fenêtre de maintenance a été mise à jour."))
}

pub async fn save(input: &MaintenanceInput, window: Option<MaintenanceWindow>) -> laravel::Result<MaintenanceWindow> {
    let schedule = schedule(input).await?;
    let reason = input.reason.as_deref().filter(|reason| !reason.is_empty());

    let window = match window {
        Some(mut window) => {
            update!(window {
                title: &input.title,
                reason,
                kind: &input.kind,
                timezone: &input.timezone,
                starts_at: schedule.starts_at,
                ends_at: schedule.ends_at,
                weekdays: Json(schedule.weekdays.clone()),
                start_time: schedule.start_time.clone(),
                end_time: schedule.end_time.clone(),
                active: input.active,
            })
            .await?;
            window
        }
        None => {
            create!(MaintenanceWindow {
                title: &input.title,
                reason,
                kind: &input.kind,
                timezone: &input.timezone,
                starts_at: schedule.starts_at,
                ends_at: schedule.ends_at,
                weekdays: Json(schedule.weekdays.clone()),
                start_time: schedule.start_time.clone(),
                end_time: schedule.end_time.clone(),
                active: input.active,
            })
            .await?
        }
    };
    sync_targets(window.id, &schedule.monitor_ids).await?;

    Ok(window)
}

pub async fn destroy(Authenticated(user): Authenticated<User>, window: MaintenanceWindow) -> laravel::Result<Redirect> {
    user.authorize(MonitoringPolicy::manage, ()).await?;

    window.delete().await?;

    Ok(redirect!(index).with("status", "La fenêtre de maintenance a été supprimée."))
}

async fn schedule(input: &MaintenanceInput) -> laravel::Result<Schedule> {
    let mut errors = InvalidInput::new();
    let mut schedule = Schedule {
        starts_at: None,
        ends_at: None,
        weekdays: Vec::new(),
        start_time: None,
        end_time: None,
        monitor_ids: Vec::new(),
    };

    if input.kind == "once" {
        let parse = |value: &Option<String>| value.as_deref().and_then(|value| value.parse::<DateTime>().ok());
        schedule.starts_at = parse(&input.starts_at);
        schedule.ends_at = parse(&input.ends_at);
        match (schedule.starts_at, schedule.ends_at) {
            (Some(start), Some(end)) if end > start => {}
            (Some(_), Some(_)) => {
                errors.add("ends_at", "La fin doit suivre le début.");
            }
            (None, _) => {
                errors.add("starts_at", "Indiquez la date et l'heure de début.");
            }
            (_, None) => {
                errors.add("ends_at", "Indiquez la date et l'heure de fin.");
            }
        }
    } else {
        let mut weekdays = input.weekdays.clone();
        weekdays.sort_unstable();
        weekdays.dedup();
        if weekdays.is_empty() || weekdays.iter().any(|day| !(1..=7).contains(day)) {
            errors.add("weekdays", "Choisissez au moins un jour de la semaine.");
        }
        schedule.weekdays = weekdays;
        for (field, value, target) in [
            ("start_time", &input.start_time, &mut schedule.start_time),
            ("end_time", &input.end_time, &mut schedule.end_time),
        ] {
            match maintenance::parse_time(value.as_deref()) {
                Some(time) => *target = Some(time.strftime("%H:%M").to_string()),
                None => {
                    errors.add(field, "Indiquez une heure au format HH:MM.");
                }
            }
        }
        if schedule.start_time.is_some() && schedule.start_time == schedule.end_time {
            errors.add("end_time", "La fin doit différer du début.");
        }
    }

    let requested: Vec<Uuid> = input.monitor_ids.iter().filter_map(|id| id.parse().ok()).collect();
    schedule.monitor_ids = Monitor::query()
        .filter(Monitor::id.is_in(requested))
        .pluck(Monitor::id)
        .await?;
    if schedule.monitor_ids.is_empty() {
        errors.add("monitor_ids", "Choisissez au moins un moniteur.");
    }

    if errors.is_empty() {
        Ok(schedule)
    } else {
        Err(errors.into())
    }
}

async fn sync_targets(window_id: i64, monitor_ids: &[Uuid]) -> laravel::Result<()> {
    db::transaction(async |_| {
        db::query!("DELETE FROM monitor_maintenance_targets WHERE maintenance_window_id = {window_id}")
            .delete()
            .await?;
        for monitor_id in monitor_ids {
            db::query!(
                "INSERT INTO monitor_maintenance_targets (maintenance_window_id, monitor_id) VALUES ({window_id}, {monitor_id})"
            )
            .insert()
            .await?;
        }

        Ok(())
    })
    .await
}

pub async fn window_json(window: &MaintenanceWindow) -> laravel::Result<Value> {
    let window_id = window.id;
    let monitor_ids: Vec<Uuid> =
        db::query!("SELECT monitor_id FROM monitor_maintenance_targets WHERE maintenance_window_id = {window_id}")
            .select_as()
            .await?;
    let now = now();
    let upcoming = maintenance::intervals(window, now, now + (24 * 14).hours());
    let in_progress = window.active
        && upcoming
            .first()
            .is_some_and(|interval| interval.start <= now.as_millisecond());

    Ok(json!({
        "id": window.id,
        "title": window.title,
        "reason": window.reason,
        "kind": window.kind,
        "timezone": window.timezone,
        "starts_at": window.starts_at.map(|at| at.strftime("%Y-%m-%dT%H:%M").to_string()),
        "ends_at": window.ends_at.map(|at| at.strftime("%Y-%m-%dT%H:%M").to_string()),
        "weekdays": *window.weekdays,
        "start_time": window.start_time,
        "end_time": window.end_time,
        "active": window.active,
        "monitor_ids": monitor_ids,
        "inProgress": in_progress,
        "nextStart": upcoming.iter().find(|interval| interval.start > now.as_millisecond()).map(|interval| crate::monitoring::from_millis(interval.start)),
    }))
}
