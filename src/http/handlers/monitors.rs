use std::collections::HashMap;

use laravel::auth::Authenticated;
use laravel::config::Section;
use laravel::container::Inject;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::str::Uuid;
use pulsamet_monitoring::store;
use serde_json::{Value, json};

use crate::cloudflare::latency;
use crate::config::monitoring::Monitoring;
use crate::models::{
    Monitor, MonitorDomainState, MonitorIncident, MonitorPolicy, MonitorState, MonitorTlsState, MonitorType,
    NotificationChannel, OutboxMessage, Site, User,
};
use crate::monitoring::form::{self, MonitorInput};
use crate::monitoring::stats::{self, Range, Window};
use crate::monitoring::{heartbeat, maintenance, millis, now, to_offset};
use crate::services::clickhouse::Clickhouse;

pub mod checks;
pub mod impact;
pub mod pause;
pub mod tests;

#[laravel::query]
pub struct ShowQuery {
    #[default]
    pub range: Range,
}

pub async fn index(
    Authenticated(user): Authenticated<User>,
    clickhouse: Inject<Clickhouse>,
    request: Request,
) -> laravel::Result<Page> {
    let monitors = Monitor::visible_to(&user).await?;
    let sites = user.visible_sites().await?;
    let availability = availabilities(&clickhouse, &monitors).await?;
    let open_incidents = MonitorIncident::query()
        .filter(MonitorIncident::ended_at.is_null())
        .filter(MonitorIncident::monitor_id.is_in(monitors.iter().map(|monitor| monitor.id).collect::<Vec<_>>()))
        .count()
        .await?;

    let timezones: HashMap<i64, &str> = sites
        .iter()
        .map(|(site, _)| (site.id, site.timezone.as_str()))
        .collect();
    let located: Vec<(&Monitor, &str)> = monitors
        .iter()
        .map(|monitor| {
            let timezone = monitor
                .site_id
                .and_then(|id| timezones.get(&id).copied())
                .unwrap_or("UTC");
            (monitor, timezone)
        })
        .collect();
    let mut histories = stats::daily_recent(&clickhouse, &located, 30).await?;

    let mut rows = Vec::with_capacity(monitors.len());
    for monitor in &monitors {
        let (day, month) = availability.get(&monitor.id).copied().unwrap_or_default();
        let mut row = summary(monitor, day, month).await?;
        row["days"] = json!(histories.remove(&monitor.id).unwrap_or_default());
        rows.push(row);
    }
    let sites: Vec<Value> = sites
        .iter()
        .map(|(site, can_manage)| json!({ "id": site.id, "name": site.name, "canManage": can_manage }))
        .collect();

    Ok(inertia::render(
        "Monitoring/Index",
        props! {
            monitors => rows,
            sites,
            openIncidents => open_incidents,
            canCreate => user.is_admin || sites.iter().any(|site| site["canManage"] == true),
            isAdmin => user.is_admin,
            apiToken => user.api_token_hint.as_ref().map(|hint| json!({ "hint": hint })),
            newApiToken => request.session().ok().and_then(|session| session.get::<String>(crate::http::handlers::api_token::NEW_TOKEN)),
        },
    ))
}

pub async fn create(Authenticated(user): Authenticated<User>) -> laravel::Result<Page> {
    let sites = manageable_sites(&user).await?;
    if !user.is_admin && sites.is_empty() {
        laravel::abort!(403);
    }

    let defaults = json!({
        "name": "",
        "site_id": sites.first().and_then(|site| site["id"].as_i64()).filter(|_| !user.is_admin),
        "type": "http",
        "url": "https://",
        "method": "GET",
        "headers": [],
        "body": null,
        "auth_mode": "none",
        "has_auth_secret": false,
        "expected_status": "200-299",
        "content_match_mode": null,
        "content_match_text": null,
        "assertions": [],
        "max_redirects": 5,
        "host": null,
        "port": null,
        "dns_name": null,
        "dns_record_type": "A",
        "dns_expected": null,
        "dns_resolver": null,
        "interval_seconds": 60,
        "timeout_seconds": 10,
        "max_retries": 2,
        "retry_interval_seconds": 15,
        "slow_threshold_ms": null,
        "heartbeat_grace_minutes": heartbeat::DEFAULT_GRACE_SECONDS / 60,
        "domain_check_enabled": true,
        "domain_thresholds": "30, 15, 7, 3, 1",
        "channel_ids": default_channels().await?,
        "enabled": true,
    });

    Ok(inertia::render(
        "Monitoring/Create",
        props! { monitor => defaults, options => options(&user, sites).await? },
    ))
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    settings: Section<Monitoring>,
    Valid(input): Valid<MonitorInput>,
) -> laravel::Result<Redirect> {
    let site = match input.site_id {
        Some(id) => Some(Site::find_or_fail(id).await?),
        None => None,
    };
    user.authorize(MonitorPolicy::create, site).await?;

    let monitor = form::create(input, &settings).await?;

    Ok(redirect!(show, &monitor).with(
        "status",
        "Le moniteur a été créé ; son premier contrôle arrive dans moins d'un intervalle.",
    ))
}

pub async fn show(
    Authenticated(user): Authenticated<User>,
    monitor: Monitor,
    Query(query): Query<ShowQuery>,
    clickhouse: Inject<Clickhouse>,
) -> laravel::Result<Page> {
    user.authorize(MonitorPolicy::view, &monitor).await?;

    let range = query.range;
    let window = Window::ending_now(range);
    let timezone = timezone(&monitor).await?;
    let can_update = user.can(MonitorPolicy::update, &monitor).await?;
    let quarter = Window::ending_now(Range::Quarter);
    let (summary_stats, days, latency) = tokio::try_join!(
        stats::summary(&clickhouse, &monitor, &window),
        stats::daily(&clickhouse, &monitor, &quarter, &timezone),
        stats::latency_series(&clickhouse, &monitor, range, &window),
    )?;
    let incidents = MonitorIncident::query()
        .filter(MonitorIncident::monitor_id.eq(monitor.id))
        .order_by(MonitorIncident::first_failure_at.desc())
        .limit(20)
        .get()
        .await?;
    let notifications = OutboxMessage::query()
        .filter(OutboxMessage::monitor_id.eq(monitor.id))
        .order_by(OutboxMessage::created_at.desc())
        .limit(20)
        .get()
        .await?;
    let channel_names: HashMap<i64, String> = NotificationChannel::query()
        .get()
        .await?
        .into_iter()
        .map(|channel| (channel.id, channel.name))
        .collect();
    let checks = store::recent(clickhouse.client(), monitor.id, 25, 0).await?;

    Ok(inertia::render(
        "Monitoring/Show",
        props! {
            monitor => summary(&monitor, None, None).await?,
            range => range.as_str(),
            timezone,
            stats => summary_stats,
            days,
            latency,
            incidents => incidents.iter().map(incident_json).collect::<Vec<_>>(),
            checks => checks.iter().map(checks::check_json).collect::<Vec<_>>(),
            certificate => certificate(&monitor).await?,
            domain => domain(&monitor).await?,
            notifications => notifications.iter().map(|message| json!({
                "id": message.id,
                "event": message.event_type,
                "channel": channel_names.get(&message.channel_id),
                "status": message.status,
                "attempts": message.attempts,
                "error": message.last_error,
                "sentAt": message.sent_at,
                "createdAt": message.created_at,
            })).collect::<Vec<_>>(),
            heartbeatUrl => heartbeat_url(&monitor, can_update),
            canUpdate => can_update,
            realUserLatency => inertia::defer(async move || real_user_latency(&clickhouse, &monitor, range, &window).await),
        },
    ))
}

async fn real_user_latency(
    clickhouse: &Clickhouse,
    monitor: &Monitor,
    range: Range,
    window: &Window,
) -> laravel::Result<Value> {
    let Some(site_id) = monitor.site_id else {
        return Ok(Value::Null);
    };

    let points = latency::real_user(
        clickhouse,
        site_id,
        window.from.as_second(),
        window.to.as_second(),
        i64::from(range.bucket_seconds()),
    )
    .await;

    Ok(match points {
        Ok(points) => json!(points),
        Err(error) => {
            tracing::warn!(%error, "Cloudflare origin latency unavailable");

            Value::Null
        }
    })
}

pub async fn edit(Authenticated(user): Authenticated<User>, monitor: Monitor) -> laravel::Result<Page> {
    user.authorize(MonitorPolicy::update, &monitor).await?;

    let mut editable = form::editable(&monitor);
    editable["channel_ids"] = json!(monitor.channels().query().pluck(NotificationChannel::id).await?);
    let sites = manageable_sites(&user).await?;

    Ok(inertia::render(
        "Monitoring/Edit",
        props! { monitor => editable, options => options(&user, sites).await? },
    ))
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    mut monitor: Monitor,
    settings: Section<Monitoring>,
    request: Request,
) -> laravel::Result<Redirect> {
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

    Ok(Redirect::back().with("status", "Les modifications ont été enregistrées."))
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    monitor: Monitor,
    clickhouse: Inject<Clickhouse>,
) -> laravel::Result<Redirect> {
    user.authorize(MonitorPolicy::update, &monitor).await?;

    let id = monitor.id;
    monitor.delete().await?;
    store::delete_monitor_checks(clickhouse.client(), id).await?;

    Ok(redirect!(index).with("status", "Le moniteur et son historique ont été supprimés."))
}

/// Disponibilité 24 h et 30 j de chaque moniteur, en deux requêtes pour toute la liste.
pub async fn availabilities(
    clickhouse: &Clickhouse,
    monitors: &[Monitor],
) -> laravel::Result<HashMap<Uuid, (Option<f64>, Option<f64>)>> {
    let ids: Vec<Uuid> = monitors.iter().map(|monitor| monitor.id).collect();
    let to = now();
    let (day, month) = tokio::try_join!(
        store::counts_by_monitor(clickhouse.client(), &ids, to_offset(to - 24.hours()), to_offset(to)),
        store::counts_by_monitor(
            clickhouse.client(),
            &ids,
            to_offset(to - (24 * 30).hours()),
            to_offset(to)
        ),
    )?;
    let lookup = |rows: &[store::MonitorCounts], monitor: &Monitor| {
        rows.iter()
            .find(|row| row.monitor_id == monitor.id && row.monitor_type == monitor.kind.as_str())
            .and_then(|row| pulsamet_monitoring::stats::availability(row.up, row.valid))
    };

    Ok(monitors
        .iter()
        .map(|monitor| (monitor.id, (lookup(&day, monitor), lookup(&month, monitor))))
        .collect())
}

/// Vue d'un moniteur sans aucun secret : la cible est affichée masquée.
pub async fn summary(monitor: &Monitor, day: Option<f64>, month: Option<f64>) -> laravel::Result<Value> {
    let in_maintenance = monitor.enabled && maintenance::is_active(monitor.id, now()).await?;

    Ok(json!({
        "id": monitor.id,
        "name": monitor.name,
        "type": monitor.kind,
        "siteId": monitor.site_id,
        "target": monitor.display_target(),
        "method": monitor.method,
        "state": monitor.state,
        "displayState": display_state(monitor, in_maintenance),
        "enabled": monitor.enabled,
        "pausedUntil": monitor.paused_until,
        "availability24h": day,
        "availability30d": month,
        "lastLatencyMs": monitor.last_latency_ms,
        "lastError": monitor.last_error_category.as_deref().map(|category| crate::monitoring::notifications::explain(monitor, category, monitor.last_status_code, monitor.last_error_detail.as_deref())),
        "lastCheckAt": monitor.last_check_at,
        "lastHeartbeatAt": monitor.last_heartbeat_at,
        "nextCheckAt": monitor.enabled.then_some(monitor.next_check_at).flatten(),
        "intervalSeconds": monitor.interval_seconds,
        "timeoutSeconds": monitor.timeout_ms / 1000,
        "maxRetries": monitor.max_retries,
        "importBatchId": monitor.import_batch_id,
        "createdAt": monitor.created_at,
    }))
}

/// L'adresse contient le secret du moniteur : seuls ceux qui peuvent le modifier la voient.
fn heartbeat_url(monitor: &Monitor, can_update: bool) -> Option<String> {
    heartbeat::url(monitor).filter(|_| can_update && monitor.kind == MonitorType::Heartbeat)
}

/// MAINTENANCE et PAUSED sont des états de présentation ; l'état réel reste celui de la machine à états.
fn display_state(monitor: &Monitor, in_maintenance: bool) -> &'static str {
    if !monitor.enabled || monitor.state == MonitorState::Paused {
        "paused"
    } else if in_maintenance {
        "maintenance"
    } else {
        match monitor.state {
            MonitorState::Up => "up",
            MonitorState::Down => "down",
            MonitorState::Suspect => "suspect",
            _ => "unknown",
        }
    }
}

pub fn incident_json(incident: &MonitorIncident) -> Value {
    let end = incident.ended_at.unwrap_or_else(now);

    json!({
        "id": incident.id,
        "firstFailureAt": incident.first_failure_at,
        "confirmedAt": incident.confirmed_at,
        "endedAt": incident.ended_at,
        "endReason": incident.end_reason,
        "error": crate::monitoring::notifications::category(&incident.error_category).map(|category| category.label()),
        "statusCode": incident.status_code,
        "detail": incident.detail,
        "attempts": incident.attempts,
        "durationMs": millis(end) - millis(incident.first_failure_at),
        "imported": incident.imported,
    })
}

async fn certificate(monitor: &Monitor) -> laravel::Result<Option<Value>> {
    let state = MonitorTlsState::first_where(MonitorTlsState::monitor_id.eq(monitor.id)).await?;

    Ok(state.map(|state| {
        json!({
            "state": state.state,
            "expiresAt": state.expires_at,
            "checkedAt": state.checked_at,
        })
    }))
}

async fn domain(monitor: &Monitor) -> laravel::Result<Option<Value>> {
    let Some(domain) = monitor
        .registered_domain
        .as_deref()
        .filter(|_| monitor.domain_check_enabled)
    else {
        return Ok(None);
    };
    let state = MonitorDomainState::first_where(MonitorDomainState::domain.eq(domain)).await?;

    Ok(Some(json!({
        "domain": domain,
        "state": state.as_ref().map_or("unknown", |state| state.state.as_str()),
        "expiresAt": state.as_ref().and_then(|state| state.expires_at),
        "source": state.as_ref().and_then(|state| state.source.clone()),
        "checkedAt": state.as_ref().and_then(|state| state.checked_at),
        "lastReliableAt": state.as_ref().and_then(|state| state.last_reliable_at),
        "error": state.as_ref().and_then(|state| state.last_error.clone()),
    })))
}

async fn timezone(monitor: &Monitor) -> laravel::Result<String> {
    Ok(match monitor.site_id {
        Some(id) => Site::find(id)
            .await?
            .map_or_else(|| "UTC".to_owned(), |site| site.timezone),
        None => "UTC".to_owned(),
    })
}

async fn manageable_sites(user: &User) -> laravel::Result<Vec<Value>> {
    Ok(user
        .visible_sites()
        .await?
        .into_iter()
        .filter(|(_, can_manage)| user.is_admin || *can_manage)
        .map(|(site, _)| json!({ "id": site.id, "name": site.name, "domain": site.domain }))
        .collect())
}

pub(crate) async fn default_channels() -> laravel::Result<Vec<i64>> {
    NotificationChannel::query()
        .filter(NotificationChannel::is_default.eq(true))
        .filter(NotificationChannel::enabled.eq(true))
        .pluck(NotificationChannel::id)
        .await
}

async fn options(user: &User, sites: Vec<Value>) -> laravel::Result<Value> {
    let custom_resolvers = laravel::config().section::<Monitoring>().custom_resolvers;
    let channels: Vec<Value> = NotificationChannel::query()
        .order_by(NotificationChannel::name)
        .get()
        .await?
        .iter()
        .map(|channel| json!({ "id": channel.id, "name": channel.name, "type": channel.kind, "enabled": channel.enabled }))
        .collect();

    Ok(json!({
        "sites": sites,
        "allowSiteless": user.is_admin,
        "channels": channels,
        "intervals": form::INTERVALS,
        "heartbeatIntervals": heartbeat::INTERVALS,
        "customResolvers": custom_resolvers,
    }))
}
