mod support;

use app::models::{
    ChannelSettings, ChannelType, JobKind, JobStatus, MaintenanceWindow, Monitor, MonitorIncident, MonitorJob,
    MonitorState, MonitorType, NotificationChannel, OutboxMessage, OutboxStatus,
};
use app::monitoring::{heartbeat, maintenance, notifications, scheduler};
use laravel::db::{self, Json};
use laravel::http::client;
use laravel::model::{create, update};
use laravel::testing::prelude::*;
use laravel::time::{Timestamp, ToSpan};
use pulsamet_monitoring::{CheckResult, ErrorCategory};

fn at(value: &str) -> Timestamp {
    value.parse().unwrap()
}

fn up() -> CheckResult {
    CheckResult::up(120)
}

fn down() -> CheckResult {
    let mut result = CheckResult::failed(ErrorCategory::UnexpectedStatus, "HTTP 503");
    result.status_code = Some(503);
    result
}

async fn monitor(max_retries: i16) -> laravel::Result<Monitor> {
    let mut monitor = Monitor::factory().create().await?;
    update!(monitor { max_retries }).await?;

    Ok(monitor)
}

async fn webhook_channel(monitor: &Monitor) -> laravel::Result<NotificationChannel> {
    let settings = ChannelSettings {
        webhook_url: Some("https://93.184.215.14/hooks/pulsamet".to_owned()),
        signing_secret: Some("whsec_test".to_owned()),
        ..ChannelSettings::default()
    };
    let channel = create!(NotificationChannel {
        name: "Astreinte",
        kind: ChannelType::Webhook,
        settings: settings,
        enabled: true,
        is_default: false,
        weekly_digest: false,
    })
    .await?;
    monitor.channels().attach(&channel).await?;

    Ok(channel)
}

/// Un travail réservé par un worker, prêt à recevoir son résultat.
async fn running_job(monitor: &Monitor, kind: JobKind, scheduled_at: Timestamp) -> laravel::Result<MonitorJob> {
    create!(MonitorJob {
        monitor_id: monitor.id,
        kind,
        scheduled_at,
        config_version: monitor.config_version,
        attempt: 1,
        status: JobStatus::Running,
        in_maintenance: false,
    })
    .await
}

/// Joue une suite de résultats comme le ferait le worker, retries compris.
async fn play(monitor: &Monitor, results: Vec<CheckResult>) -> laravel::Result<()> {
    play_from(monitor, "2026-12-08T10:00:00Z", results).await
}

async fn play_from(monitor: &Monitor, start: &str, results: Vec<CheckResult>) -> laravel::Result<()> {
    let mut now = at(start);
    for result in results {
        let job = match pending_retry(monitor).await? {
            Some(mut retry) => {
                update!(retry {
                    status: JobStatus::Running
                })
                .await?;
                retry
            }
            None => running_job(monitor, JobKind::Periodic, now).await?,
        };
        scheduler::finish(job.id, result, now).await?;
        now += 15.seconds();
    }

    Ok(())
}

async fn pending_retry(monitor: &Monitor) -> laravel::Result<Option<MonitorJob>> {
    MonitorJob::query()
        .filter(MonitorJob::monitor_id.eq(monitor.id) & MonitorJob::kind.eq(JobKind::Retry))
        .filter(MonitorJob::status.eq(JobStatus::Pending))
        .first()
        .await
}

async fn incidents(monitor: &Monitor) -> laravel::Result<Vec<MonitorIncident>> {
    MonitorIncident::query()
        .filter(MonitorIncident::monitor_id.eq(monitor.id))
        .get()
        .await
}

async fn outbox(event: &str) -> laravel::Result<Vec<OutboxMessage>> {
    OutboxMessage::query()
        .filter(OutboxMessage::event_type.eq(event))
        .get()
        .await
}

async fn reload(monitor: &Monitor) -> laravel::Result<Monitor> {
    Ok(Monitor::find(monitor.id).await?.expect("monitor"))
}

#[laravel::test]
async fn an_isolated_failure_then_a_success_opens_no_incident(_app: Application) -> laravel::Result<()> {
    let monitor = monitor(2).await?;
    webhook_channel(&monitor).await?;

    play(&monitor, vec![up(), down(), up()]).await?;

    assert_eq!(reload(&monitor).await?.state, MonitorState::Up);
    assert!(incidents(&monitor).await?.is_empty());
    assert!(outbox("monitor.down").await?.is_empty());

    Ok(())
}

#[laravel::test]
async fn three_failures_open_one_incident_and_a_success_closes_it(_app: Application) -> laravel::Result<()> {
    let monitor = monitor(2).await?;
    webhook_channel(&monitor).await?;

    play(&monitor, vec![down(), down()]).await?;
    let retry = pending_retry(&monitor).await?.expect("third attempt planned");
    assert_eq!(reload(&monitor).await?.state, MonitorState::Suspect);
    assert_eq!(retry.attempt, 3);
    assert!(incidents(&monitor).await?.is_empty());

    play_from(&monitor, "2026-12-08T10:00:30Z", vec![down(), down(), up()]).await?;

    let incidents = incidents(&monitor).await?;
    assert_eq!(incidents.len(), 1);
    let incident = &incidents[0];
    assert_eq!(incident.error_category, "unexpected_status");
    assert_eq!(incident.first_failure_at, at("2026-12-08T10:00:00Z"));
    assert!(incident.confirmed_at > incident.first_failure_at);
    assert_eq!(incident.end_reason.as_deref(), Some("recovered"));
    assert_eq!(outbox("monitor.down").await?.len(), 1);
    assert_eq!(outbox("monitor.up").await?.len(), 1);
    assert_eq!(reload(&monitor).await?.state, MonitorState::Up);

    Ok(())
}

#[laravel::test]
async fn without_retries_the_first_failure_opens_the_incident(_app: Application) -> laravel::Result<()> {
    let monitor = monitor(0).await?;

    play(&monitor, vec![down()]).await?;

    assert_eq!(reload(&monitor).await?.state, MonitorState::Down);
    assert_eq!(incidents(&monitor).await?.len(), 1);
    assert!(pending_retry(&monitor).await?.is_none());

    Ok(())
}

#[laravel::test]
async fn replaying_a_finished_job_counts_it_once(_app: Application) -> laravel::Result<()> {
    let monitor = monitor(0).await?;
    let job = running_job(&monitor, JobKind::Periodic, at("2026-12-08T10:00:00Z")).await?;

    scheduler::finish(job.id, down(), at("2026-12-08T10:00:01Z")).await?;
    scheduler::finish(job.id, down(), at("2026-12-08T10:00:02Z")).await?;

    let monitor = reload(&monitor).await?;
    assert_eq!(monitor.failure_count, 1);
    assert_eq!(incidents(&monitor).await?.len(), 1);

    Ok(())
}

#[laravel::test]
async fn an_expired_lease_is_claimed_again_and_a_stale_slot_stays_unobserved(_app: Application) -> laravel::Result<()> {
    let monitor = monitor(2).await?;
    let now = scheduler_now();
    let job = running_job(&monitor, JobKind::Periodic, now).await?;
    let mut crashed = job.clone();
    update!(crashed {
        lease_until: Some(now - 1.seconds())
    })
    .await?;

    let claimed = scheduler::claim(10, now).await?;
    assert_eq!(claimed.iter().map(|job| job.id).collect::<Vec<_>>(), [job.id]);

    let old = running_job(&monitor, JobKind::Periodic, now - 1.hours()).await?;
    let settings = monitoring_settings();
    scheduler::run(old.clone(), &settings).await?;

    let old = MonitorJob::find(old.id).await?.expect("job");
    assert_eq!(old.status, JobStatus::Skipped);
    assert_eq!(reload(&monitor).await?.state, MonitorState::Unknown);

    Ok(())
}

fn monitoring_settings() -> app::config::monitoring::Monitoring {
    laravel::config()
        .section::<app::config::monitoring::Monitoring>()
        .clone()
}

fn scheduler_now() -> Timestamp {
    app::monitoring::now()
}

#[laravel::test]
async fn missed_slots_are_not_replayed_in_a_burst(_app: Application) -> laravel::Result<()> {
    let mut monitor = monitor(2).await?;
    let now = scheduler_now();
    update!(monitor {
        next_check_at: Some(now - 10.minutes())
    })
    .await?;

    scheduler::plan_due(now).await?;
    scheduler::plan_due(now).await?;

    let jobs = MonitorJob::query()
        .filter(MonitorJob::monitor_id.eq(monitor.id))
        .count()
        .await?;
    assert_eq!(jobs, 1);
    assert!(reload(&monitor).await?.next_check_at.expect("next") > now);

    Ok(())
}

#[laravel::test]
async fn a_pending_retry_blocks_a_new_periodic_sequence(_app: Application) -> laravel::Result<()> {
    let mut monitor = monitor(2).await?;
    play(&monitor, vec![down()]).await?;
    let now = scheduler_now();
    update!(monitor {
        next_check_at: Some(now)
    })
    .await?;

    scheduler::plan_due(now).await?;

    let periodic = MonitorJob::query()
        .filter(MonitorJob::monitor_id.eq(monitor.id) & MonitorJob::kind.eq(JobKind::Periodic))
        .filter(MonitorJob::status.eq(JobStatus::Pending))
        .count()
        .await?;
    assert_eq!(periodic, 0);

    Ok(())
}

#[laravel::test]
async fn manual_tests_and_stale_results_do_not_change_the_state(_app: Application) -> laravel::Result<()> {
    let mut monitor = monitor(0).await?;
    let manual = running_job(&monitor, JobKind::Manual, at("2026-12-08T10:00:00Z")).await?;
    let stale = running_job(&monitor, JobKind::Periodic, at("2026-12-08T10:00:00Z")).await?;
    update!(monitor { config_version: 2 }).await?;

    scheduler::finish(manual.id, down(), at("2026-12-08T10:00:01Z")).await?;
    scheduler::finish(stale.id, down(), at("2026-12-08T10:00:01Z")).await?;

    let monitor = reload(&monitor).await?;
    assert_eq!(monitor.state, MonitorState::Unknown);
    assert!(incidents(&monitor).await?.is_empty());
    let manual = MonitorJob::find(manual.id).await?.expect("job");
    assert_eq!(manual.status, JobStatus::Done);
    assert!(manual.result.is_some());

    Ok(())
}

#[laravel::test]
async fn pausing_closes_the_observed_period_without_a_recovery(_app: Application) -> laravel::Result<()> {
    let monitor = monitor(0).await?;
    webhook_channel(&monitor).await?;
    play(&monitor, vec![down()]).await?;

    let mut monitor = reload(&monitor).await?;
    scheduler::pause(&mut monitor, None).await?;

    assert_eq!(monitor.state, MonitorState::Paused);
    assert_eq!(incidents(&monitor).await?[0].end_reason.as_deref(), Some("paused"));
    assert!(outbox("monitor.up").await?.is_empty());

    scheduler::resume(&mut monitor).await?;
    assert_eq!(monitor.state, MonitorState::Unknown);

    Ok(())
}

#[laravel::test]
async fn a_timed_pause_ends_by_itself(_app: Application) -> laravel::Result<()> {
    let monitor = monitor(0).await?;
    let now = scheduler_now();
    let mut monitor = reload(&monitor).await?;
    scheduler::pause(&mut monitor, Some(now + 10.minutes())).await?;

    scheduler::resume_expired(now + 5.minutes()).await?;
    assert_eq!(reload(&monitor).await?.state, MonitorState::Paused);

    scheduler::resume_expired(now + 11.minutes()).await?;
    let resumed = reload(&monitor).await?;
    assert!(resumed.enabled);
    assert_eq!(resumed.state, MonitorState::Unknown);
    assert_eq!(resumed.paused_until, None);

    Ok(())
}

#[laravel::test]
async fn maintenance_holds_the_alert_until_the_window_ends(_app: Application) -> laravel::Result<()> {
    let monitor = monitor(0).await?;
    webhook_channel(&monitor).await?;
    let now = scheduler_now();
    let window = create!(MaintenanceWindow {
        title: "Migration",
        kind: "once",
        timezone: "UTC",
        starts_at: Some(
            (now - 1.hours())
                .to_zoned_datetime(laravel::time::tz::TimeZone::UTC)
                .datetime()
        ),
        ends_at: Some(
            (now + 1.hours())
                .to_zoned_datetime(laravel::time::tz::TimeZone::UTC)
                .datetime()
        ),
        weekdays: Json(Vec::<i8>::new()),
        active: true,
    })
    .await?;
    let (window_id, monitor_id) = (window.id, monitor.id);
    db::query!(
        "INSERT INTO monitor_maintenance_targets (maintenance_window_id, monitor_id) VALUES ({window_id}, {monitor_id})"
    )
    .insert()
    .await?;

    let job = running_job(&monitor, JobKind::Periodic, now).await?;
    scheduler::finish(job.id, down(), now).await?;
    maintenance::release_held_alerts().await?;

    assert_eq!(incidents(&monitor).await?.len(), 1);
    assert!(outbox("monitor.down").await?.is_empty());
    assert!(MonitorJob::find(job.id).await?.expect("job").in_maintenance);

    let mut window = window;
    update!(window { active: false }).await?;
    maintenance::release_held_alerts().await?;
    maintenance::release_held_alerts().await?;

    assert_eq!(outbox("monitor.down").await?.len(), 1);

    Ok(())
}

#[laravel::test]
async fn consecutive_slow_checks_alert_once_and_a_return_to_normal_alerts_once(
    _app: Application,
) -> laravel::Result<()> {
    let mut monitor = monitor(0).await?;
    update!(monitor {
        slow_threshold_ms: Some(500)
    })
    .await?;
    webhook_channel(&monitor).await?;

    play_from(
        &monitor,
        "2026-12-08T11:00:00Z",
        vec![CheckResult::up(900), CheckResult::up(900)],
    )
    .await?;
    assert!(outbox("monitor.slow").await?.is_empty());

    play_from(
        &monitor,
        "2026-12-08T12:00:00Z",
        vec![CheckResult::up(900), CheckResult::up(900)],
    )
    .await?;
    assert_eq!(outbox("monitor.slow").await?.len(), 1);
    assert_eq!(reload(&monitor).await?.state, MonitorState::Up);
    assert!(incidents(&monitor).await?.is_empty());

    play_from(
        &monitor,
        "2026-12-08T13:00:00Z",
        vec![CheckResult::up(100), CheckResult::up(100)],
    )
    .await?;
    assert!(outbox("monitor.slow_recovered").await?.is_empty());

    play_from(
        &monitor,
        "2026-12-08T14:00:00Z",
        vec![CheckResult::up(100), CheckResult::up(100)],
    )
    .await?;
    assert_eq!(outbox("monitor.slow").await?.len(), 1);
    assert_eq!(outbox("monitor.slow_recovered").await?.len(), 1);

    Ok(())
}

#[laravel::test]
async fn a_failure_or_a_pause_restarts_the_slow_count(_app: Application) -> laravel::Result<()> {
    let mut monitor = monitor(0).await?;
    update!(monitor {
        slow_threshold_ms: Some(500)
    })
    .await?;
    webhook_channel(&monitor).await?;

    play_from(
        &monitor,
        "2026-12-08T15:00:00Z",
        vec![CheckResult::up(900), CheckResult::up(900), down()],
    )
    .await?;
    play_from(
        &monitor,
        "2026-12-08T16:00:00Z",
        vec![CheckResult::up(900), CheckResult::up(900)],
    )
    .await?;
    assert!(outbox("monitor.slow").await?.is_empty());

    let mut monitor = reload(&monitor).await?;
    scheduler::pause(&mut monitor, None).await?;
    assert_eq!(reload(&monitor).await?.slow_streak, 0);

    Ok(())
}

#[laravel::test]
async fn webhook_deliveries_are_signed_and_retried(_app: Application) -> laravel::Result<()> {
    let http = client::fake().with("93.184.215.14/*", 500);
    let monitor = monitor(0).await?;
    webhook_channel(&monitor).await?;
    play(&monitor, vec![down()]).await?;
    let settings = monitoring_settings();

    notifications::deliver_due(&settings, 10).await?;

    let message = &outbox("monitor.down").await?[0];
    assert_eq!(message.status, OutboxStatus::Pending);
    assert_eq!(message.attempts, 1);
    assert_eq!(message.last_error.as_deref(), Some("HTTP 500"));
    assert!(message.next_attempt_at > scheduler_now());

    http.assert_sent(|request| {
        let timestamp = request.header("x-pulsamet-timestamp").unwrap_or_default();
        let expected = notifications::sign("whsec_test", timestamp, request.body());
        let body: serde_json::Value = request.json().unwrap();
        request.header("x-pulsamet-signature") == Some(format!("v1={expected}").as_str())
            && body["event"] == "monitor.down"
            && body["version"] == 1
            && body["incident"]["status_code"] == 503
            && !String::from_utf8_lossy(request.body()).contains("whsec_test")
    });

    Ok(())
}

#[laravel::test]
async fn webhooks_to_private_networks_are_refused(_app: Application) -> laravel::Result<()> {
    let http = client::fake();
    let monitor = monitor(0).await?;
    let mut channel = webhook_channel(&monitor).await?;
    let settings = ChannelSettings {
        webhook_url: Some("https://169.254.169.254/latest".to_owned()),
        signing_secret: Some("whsec_test".to_owned()),
        ..ChannelSettings::default()
    };
    update!(channel { settings }).await?;
    play(&monitor, vec![down()]).await?;

    notifications::deliver_due(&monitoring_settings(), 10).await?;

    http.assert_sent_count(0);
    let message = &outbox("monitor.down").await?[0];
    assert_eq!(
        message.last_error.as_deref(),
        Some("Destination interdite ou introuvable")
    );

    Ok(())
}

async fn scheduled_task(last_signal: Option<&str>) -> laravel::Result<Monitor> {
    let mut monitor = Monitor::factory().create().await?;
    update!(monitor {
        kind: MonitorType::Heartbeat,
        interval_seconds: 3600,
        heartbeat_grace_seconds: 300,
        max_retries: 0_i16,
        last_heartbeat_at: last_signal.map(at),
        next_check_at: Some(at("2026-12-08T12:00:00Z")),
    })
    .await?;

    Ok(monitor)
}

async fn check_scheduled_task(monitor: &Monitor, now: Timestamp) -> laravel::Result<Monitor> {
    let monitor = reload(monitor).await?;
    let job = running_job(&monitor, JobKind::Periodic, now).await?;
    scheduler::finish(job.id, heartbeat::evaluate(&monitor, now), now).await?;

    reload(&monitor).await
}

#[laravel::test]
async fn a_scheduled_task_goes_down_when_its_signal_is_late_and_recovers_on_the_next_one(
    _app: Application,
) -> laravel::Result<()> {
    let monitor = scheduled_task(Some("2026-12-08T10:00:00Z")).await?;

    let checked = check_scheduled_task(&monitor, at("2026-12-08T11:04:00Z")).await?;
    assert_eq!(checked.state, MonitorState::Up);
    assert!(incidents(&monitor).await?.is_empty());

    let checked = check_scheduled_task(&monitor, at("2026-12-08T11:06:00Z")).await?;
    assert_eq!(checked.state, MonitorState::Down);
    let incident = incidents(&monitor).await?.remove(0);
    assert_eq!(
        notifications::explain(
            &checked,
            &incident.error_category,
            incident.status_code,
            incident.detail.as_deref()
        ),
        "La tâche n'a pas donné signe de vie depuis 1 h 06 min"
    );

    let signal = at("2026-12-08T11:10:00Z");
    heartbeat::receive(&checked, signal).await?;
    let signaled = reload(&monitor).await?;
    assert_eq!(signaled.last_heartbeat_at, Some(signal));
    assert_eq!(signaled.next_check_at, Some(signal));

    let recovered = check_scheduled_task(&monitor, signal).await?;
    assert_eq!(recovered.state, MonitorState::Up);
    assert!(incidents(&monitor).await?[0].ended_at.is_some());

    Ok(())
}

#[laravel::test]
async fn a_resumed_task_is_not_judged_before_a_full_period_and_its_grace(_app: Application) -> laravel::Result<()> {
    let monitor = scheduled_task(None).await?;
    let mut paused = reload(&monitor).await?;
    scheduler::pause(&mut paused, None).await?;
    let before = app::monitoring::now();
    scheduler::resume(&mut paused).await?;

    assert_eq!(scheduler::plan_due(before + 64.minutes()).await?, 0);
    assert_eq!(scheduler::plan_due(app::monitoring::now() + 66.minutes()).await?, 1);

    let checked = check_scheduled_task(&monitor, app::monitoring::now() + 66.minutes()).await?;
    assert_eq!(checked.state, MonitorState::Down);
    let incident = incidents(&monitor).await?.remove(0);
    assert_eq!(
        notifications::explain(&checked, &incident.error_category, None, incident.detail.as_deref()),
        "La tâche ne s'est jamais signalée"
    );

    Ok(())
}
