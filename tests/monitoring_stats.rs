mod support;

use app::models::{Monitor, MonitorIncident, Site};
use app::monitoring::impact;
use app::monitoring::stats::{self, Window};
use laravel::model::{create, update};
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use pulsamet_analytics::EventRow;
use pulsamet_monitoring::store::{self, CheckRow};
use serde_json::{Value, json};
use support::TestClickhouse;
use time::OffsetDateTime;

fn at(value: &str) -> Timestamp {
    value.parse().unwrap()
}

fn offset(value: &str) -> OffsetDateTime {
    app::monitoring::to_offset(at(value))
}

fn check(
    monitor: &Monitor,
    when: &str,
    kind: &str,
    outcome: &str,
    latency_ms: Option<u32>,
    in_maintenance: bool,
) -> CheckRow {
    CheckRow {
        check_id: laravel::str::uuid(),
        monitor_id: monitor.id,
        site_id: 0,
        scheduled_at: offset(when),
        checked_at: offset(when),
        kind: kind.to_owned(),
        outcome: outcome.to_owned(),
        monitor_type: "http".to_owned(),
        config_version: 1,
        status_code: Some(if outcome == "up" { 200 } else { 503 }),
        latency_ms,
        total_duration_ms: latency_ms,
        content_match: None,
        assertion_passed: None,
        error_category: String::new(),
        detail: String::new(),
        dns_records: Vec::new(),
        in_maintenance,
        origin: "native".to_owned(),
        probe_id: "local".to_owned(),
    }
}

async fn monitor_since(created_at: &str) -> laravel::Result<Monitor> {
    let mut monitor = Monitor::factory().create().await?;
    update!(monitor {
        created_at: at(created_at)
    })
    .await?;

    Ok(monitor)
}

async fn incident(monitor: &Monitor, from: &str, to: &str) -> laravel::Result<MonitorIncident> {
    create!(MonitorIncident {
        monitor_id: monitor.id,
        first_failure_at: at(from),
        confirmed_at: at(from),
        ended_at: Some(at(to)),
        end_reason: Some("recovered"),
        error_category: "unexpected_status",
        attempts: 3,
        down_notified: true,
        imported: false,
    })
    .await
}

fn day() -> Window {
    Window {
        from: at("2026-11-10T00:00:00Z"),
        to: at("2026-11-11T00:00:00Z"),
    }
}

#[laravel::test]
async fn statistics_follow_a_deterministic_dataset(app: Application) -> laravel::Result<()> {
    let clickhouse = TestClickhouse::start(&app).await;
    let monitor = monitor_since("2026-11-01T00:00:00Z").await?;
    let mut rows: Vec<CheckRow> = (1..=8)
        .map(|hour| {
            check(
                &monitor,
                &format!("2026-11-10T{hour:02}:00:00Z"),
                "periodic",
                "up",
                Some(hour * 100),
                false,
            )
        })
        .collect();
    rows.extend([
        check(&monitor, "2026-11-10T09:00:00Z", "periodic", "down", None, false),
        check(&monitor, "2026-11-10T09:01:00Z", "periodic", "unknown", None, false),
        check(&monitor, "2026-11-10T09:02:00Z", "manual", "down", None, false),
        check(&monitor, "2026-11-10T09:03:00Z", "retry", "down", None, false),
        check(&monitor, "2026-11-10T10:00:00Z", "periodic", "up", Some(50), true),
        check(&monitor, "2026-11-10T10:01:00Z", "periodic", "up", Some(50), true),
        check(&monitor, "2026-11-10T10:02:00Z", "periodic", "down", None, true),
        check(&monitor, "2026-11-09T23:59:59Z", "periodic", "down", None, false),
    ]);
    let mut other_type = check(&monitor, "2026-11-10T11:00:00Z", "periodic", "down", None, false);
    other_type.monitor_type = "tcp".to_owned();
    rows.push(other_type);
    store::insert_checks(clickhouse.service.client(), &rows).await?;
    incident(&monitor, "2026-11-09T23:00:00Z", "2026-11-10T00:30:00Z").await?;
    incident(&monitor, "2026-11-10T01:00:00Z", "2026-11-10T02:00:00Z").await?;
    incident(&monitor, "2026-11-10T01:30:00Z", "2026-11-10T03:00:00Z").await?;

    let summary = stats::summary(&clickhouse.service, &monitor, &day()).await?;

    assert_eq!(summary["valid_checks"], json!(12));
    assert_eq!(summary["observed_checks"], json!(13));
    assert_close(&summary["availability"], 10.0 / 12.0 * 100.0);
    assert_close(&summary["availability_outside_maintenance"], 8.0 / 9.0 * 100.0);
    assert_eq!(summary["latency"]["count"], json!(10));
    assert_eq!(summary["latency"]["min_ms"], json!(50));
    assert_eq!(summary["latency"]["p50_ms"], json!(300));
    assert_eq!(summary["latency"]["p95_ms"], json!(800));
    assert_eq!(summary["latency"]["max_ms"], json!(800));
    assert_eq!(
        summary["downtime_ms"],
        json!(150 * 60 * 1000),
        "overlapping incidents are counted once"
    );
    assert_eq!(summary["expected_checks"], json!(24 * 60));

    let days = stats::daily(&clickhouse.service, &monitor, &day(), "UTC").await?;
    assert_eq!(days[0]["status"], json!("partial"));

    Ok(())
}

#[laravel::test]
async fn recent_days_cover_every_monitor_without_gaps(app: Application) -> laravel::Result<()> {
    let clickhouse = TestClickhouse::start(&app).await;
    let monitor = monitor_since("2026-11-01T00:00:00Z").await?;
    let silent = monitor_since("2026-11-01T00:00:00Z").await?;
    let recent = app::monitoring::now() - 1.hours();
    let mut wrong_type = check(&silent, &recent.to_string(), "periodic", "down", None, false);
    wrong_type.monitor_type = "tcp".to_owned();
    store::insert_checks(
        clickhouse.service.client(),
        &[
            check(&monitor, &recent.to_string(), "periodic", "up", Some(80), false),
            wrong_type,
        ],
    )
    .await?;

    let mut histories = stats::daily_recent(&clickhouse.service, &[(&monitor, "UTC"), (&silent, "UTC")], 30).await?;
    let days = histories.remove(&monitor.id).expect("history");
    let silent_days = histories.remove(&silent.id).expect("history");

    assert_eq!(days.len(), 30);
    assert_eq!(days.iter().filter(|day| day["status"] == "up").count(), 1);
    assert!(
        days.windows(2)
            .all(|pair| pair[0]["day"].as_str() < pair[1]["day"].as_str())
    );
    assert!(silent_days.iter().all(|day| day["status"] == "unknown"));

    Ok(())
}

#[laravel::test]
async fn missing_data_is_never_shown_as_available(app: Application) -> laravel::Result<()> {
    let clickhouse = TestClickhouse::start(&app).await;
    let monitor = monitor_since("2026-11-01T00:00:00Z").await?;
    store::insert_checks(
        clickhouse.service.client(),
        &[check(
            &monitor,
            "2026-11-10T05:00:00Z",
            "periodic",
            "unknown",
            None,
            false,
        )],
    )
    .await?;

    let summary = stats::summary(&clickhouse.service, &monitor, &day()).await?;

    assert_eq!(summary["availability"], Value::Null);
    assert_eq!(summary["latency"], Value::Null);
    let days = stats::daily(&clickhouse.service, &monitor, &day(), "UTC").await?;
    assert_eq!(days[0]["status"], json!("unknown"));

    Ok(())
}

/// Visites d'une tranche : chacune est un événement isolé avec son propre identifiant de visite.
fn visits(site: &Site, when: &str, count: usize) -> Vec<EventRow> {
    let when = offset(when);
    (0..count)
        .map(|index| EventRow {
            site_id: site.id.cast_unsigned(),
            event_id: laravel::str::uuid(),
            visit_id: laravel::str::uuid(),
            visitor_key: index as u64,
            occurred_at: when + time::Duration::seconds(index as i64),
            received_at: when,
            kind: "pageview".to_owned(),
            name: String::new(),
            hostname: site.domain.clone(),
            path: "/".to_owned(),
            query: String::new(),
            referrer_domain: String::new(),
            utm_source: String::new(),
            utm_medium: String::new(),
            utm_campaign: String::new(),
            utm_term: String::new(),
            utm_content: String::new(),
            device: "desktop".to_owned(),
            browser: "Firefox".to_owned(),
            browser_version: "121".to_owned(),
            os: "Linux".to_owned(),
            country: "FR".to_owned(),
            language: "fr".to_owned(),
            props: Vec::new(),
            from_server: false,
        })
        .collect()
}

async fn paris_site(created_at: &str) -> laravel::Result<Site> {
    let mut site = Site::factory().create().await?;
    update!(site {
        timezone: "Europe/Paris",
        created_at: at(created_at)
    })
    .await?;

    Ok(site)
}

async fn site_monitor(site: &Site) -> laravel::Result<Monitor> {
    let mut monitor = Monitor::factory().create().await?;
    update!(monitor { site_id: Some(site.id) }).await?;

    Ok(monitor)
}

/// L'incident du 4 novembre à 11 h (heure de Paris, UTC+1) est comparé aux mêmes heures locales :
/// 10 h UTC le 28 octobre, mais 9 h UTC les semaines d'heure d'été.
const REFERENCE_SLOTS: [(&str, usize); 8] = [
    ("2026-10-28T10:00:00Z", 10),
    ("2026-10-28T10:15:00Z", 10),
    ("2026-10-21T09:00:00Z", 12),
    ("2026-10-21T09:15:00Z", 12),
    ("2026-10-14T09:00:00Z", 8),
    ("2026-10-14T09:15:00Z", 8),
    ("2026-10-07T09:00:00Z", 10),
    ("2026-10-07T09:15:00Z", 10),
];

async fn seed_references(clickhouse: &TestClickhouse, site: &Site) -> laravel::Result<()> {
    let mut rows: Vec<EventRow> = REFERENCE_SLOTS
        .iter()
        .flat_map(|(when, count)| visits(site, when, *count))
        .collect();
    rows.extend(visits(site, "2026-11-04T10:02:00Z", 2));
    rows.extend(visits(site, "2026-10-14T10:00:00Z", 50));
    pulsamet_analytics::insert_events(clickhouse.service.client(), &rows).await?;

    Ok(())
}

#[laravel::test]
async fn lost_visits_compare_the_same_local_slots_of_previous_weeks(app: Application) -> laravel::Result<()> {
    let clickhouse = TestClickhouse::start(&app).await;
    let site = paris_site("2026-09-01T00:00:00Z").await?;
    let monitor = site_monitor(&site).await?;
    seed_references(&clickhouse, &site).await?;
    let outage = incident(&monitor, "2026-11-04T10:00:00Z", "2026-11-04T10:30:00Z").await?;

    let result = impact::for_incident(&clickhouse.service, &monitor, &outage).await?;
    let estimate = &result["estimate"];

    assert_eq!(estimate["status"], json!("available"), "{result}");
    assert_eq!(estimate["comparables"], json!(4));
    assert_eq!(estimate["slots"], json!(2));
    assert_close(&estimate["expected"], 20.0);
    assert_eq!(estimate["observed"], json!(2));
    assert_close(&estimate["lost"], 18.0);
    assert_close(&estimate["lost_low"], 14.0);
    assert_close(&estimate["lost_high"], 22.0);

    Ok(())
}

#[laravel::test]
async fn simultaneous_incidents_of_a_site_are_merged(app: Application) -> laravel::Result<()> {
    let clickhouse = TestClickhouse::start(&app).await;
    let site = paris_site("2026-09-01T00:00:00Z").await?;
    let web = site_monitor(&site).await?;
    let api = site_monitor(&site).await?;
    seed_references(&clickhouse, &site).await?;
    let first = incident(&web, "2026-11-04T10:00:00Z", "2026-11-04T10:20:00Z").await?;
    incident(&api, "2026-11-04T10:10:00Z", "2026-11-04T10:30:00Z").await?;

    let result = impact::for_incident(&clickhouse.service, &web, &first).await?;

    assert_eq!(result["mergedIncidents"], json!(true));
    assert_close(&result["estimate"]["expected"], 20.0);
    assert_close(&result["estimate"]["lost"], 18.0);

    Ok(())
}

#[laravel::test]
async fn a_short_history_gives_no_estimate(app: Application) -> laravel::Result<()> {
    let clickhouse = TestClickhouse::start(&app).await;
    let site = paris_site("2026-10-20T00:00:00Z").await?;
    let monitor = site_monitor(&site).await?;
    seed_references(&clickhouse, &site).await?;
    let outage = incident(&monitor, "2026-11-04T10:00:00Z", "2026-11-04T10:30:00Z").await?;

    let result = impact::for_incident(&clickhouse.service, &monitor, &outage).await?;

    assert_eq!(result["estimate"]["status"], json!("unavailable"));

    let siteless = Monitor::factory().create().await?;
    let outage = incident(&siteless, "2026-11-04T10:00:00Z", "2026-11-04T10:30:00Z").await?;
    let result = impact::for_incident(&clickhouse.service, &siteless, &outage).await?;
    assert_eq!(result["estimate"]["status"], json!("unavailable"));

    Ok(())
}

#[laravel::test]
async fn the_purge_keeps_only_the_retained_history(app: Application) -> laravel::Result<()> {
    let clickhouse = TestClickhouse::start(&app).await;
    let monitor = monitor_since("2025-01-01T00:00:00Z").await?;
    let now = app::monitoring::now();
    let recent = (now - 24.hours()).to_string();
    let old = (now - (24 * 100).hours()).to_string();
    store::insert_checks(
        clickhouse.service.client(),
        &[
            check(&monitor, &recent, "periodic", "up", Some(80), false),
            check(&monitor, &old, "periodic", "up", Some(80), false),
        ],
    )
    .await?;

    app::monitoring::purge_history(&clickhouse.service, 90).await?;

    assert_eq!(store::count_checks(clickhouse.service.client(), monitor.id).await?, 1);

    Ok(())
}

fn assert_close(value: &Value, expected: f64) {
    let actual = value.as_f64().unwrap_or_else(|| panic!("{value} is not a number"));
    assert!((actual - expected).abs() < 1e-6, "expected {expected}, got {actual}");
}
