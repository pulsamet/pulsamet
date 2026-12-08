use laravel::auth::Authenticated;
use laravel::config::Section;
use laravel::container::Inject;
use laravel::http::{Created, NoContent};
use laravel::prelude::*;
use pulsamet_monitoring::store;
use serde_json::{Value, json};

use crate::config::monitoring::Monitoring;
use crate::http::handlers::monitors::{availabilities, summary};
use crate::models::{Monitor, MonitorPolicy, NotificationChannel, Site, User};
use crate::monitoring::form::{self, MonitorInput};
use crate::services::clickhouse::Clickhouse;

pub mod checks;
pub mod impact;
pub mod incidents;
pub mod pause;
pub mod resume;
pub mod stats;
pub mod test;

pub async fn index(
    Authenticated(user): Authenticated<User>,
    clickhouse: Inject<Clickhouse>,
) -> laravel::Result<Json<Value>> {
    let monitors = Monitor::visible_to(&user).await?;
    let availability = availabilities(&clickhouse, &monitors).await?;

    let mut data = Vec::with_capacity(monitors.len());
    for monitor in &monitors {
        let (day, month) = availability.get(&monitor.id).copied().unwrap_or_default();
        data.push(summary(monitor, day, month).await?);
    }

    Ok(Json(json!({ "data": data })))
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    settings: Section<Monitoring>,
    Valid(input): Valid<MonitorInput>,
) -> laravel::Result<Created<Value>> {
    let site = match input.site_id {
        Some(id) => Some(Site::find_or_fail(id).await?),
        None => None,
    };
    user.authorize(MonitorPolicy::create, site).await?;

    let monitor = form::create(input, &settings).await?;

    Ok(Created(json!({ "data": detail(&monitor).await? })))
}

pub async fn show(Authenticated(user): Authenticated<User>, monitor: Monitor) -> laravel::Result<Json<Value>> {
    user.authorize(MonitorPolicy::view, &monitor).await?;

    Ok(Json(json!({ "data": detail(&monitor).await? })))
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    mut monitor: Monitor,
    settings: Section<Monitoring>,
    request: Request,
) -> laravel::Result<Json<Value>> {
    user.authorize(MonitorPolicy::update, &monitor).await?;

    let input: MonitorInput = request.validate().await?;
    if input.site_id != monitor.site_id {
        let site = match input.site_id {
            Some(id) => Some(Site::find_or_fail(id).await?),
            None => None,
        };
        user.authorize(MonitorPolicy::create, site).await?;
    }
    form::update(&mut monitor, input, &settings).await?;

    Ok(Json(json!({ "data": detail(&monitor).await? })))
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    monitor: Monitor,
    clickhouse: Inject<Clickhouse>,
) -> laravel::Result<NoContent> {
    user.authorize(MonitorPolicy::update, &monitor).await?;

    let id = monitor.id;
    monitor.delete().await?;
    store::delete_monitor_checks(clickhouse.client(), id).await?;

    Ok(NoContent)
}

/// État courant et configuration ; les secrets ne sont signalés que par leur présence.
pub async fn detail(monitor: &Monitor) -> laravel::Result<Value> {
    let mut config = form::editable(monitor);
    config["channel_ids"] = json!(monitor.channels().query().pluck(NotificationChannel::id).await?);

    Ok(json!({
        "status": summary(monitor, None, None).await?,
        "config": config,
    }))
}
