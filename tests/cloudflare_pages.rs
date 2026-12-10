mod support;

use app::models::{Monitor, MonitorIncident, Site, SiteIntegration, SiteRole, User};
use laravel::model::{create, update};
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use pulsamet_cloudflare::{MetricRow, insert_metrics};
use serde_json::Value;
use support::{TestClickhouse, member, site};

const NOW: &str = "2026-12-10T12:00:00Z";

fn at(value: &str) -> Timestamp {
    value.parse().unwrap()
}

fn row(when: &str, dataset: &'static str, metric: &'static str, dimension: &str, value: u64) -> MetricRow {
    MetricRow {
        bucket: at(when).as_second(),
        dataset,
        metric,
        dimension: dimension.to_owned(),
        value,
        estimated: false,
    }
}

fn requests(when: &str, value: u64) -> MetricRow {
    row(when, "http", "requests", "", value)
}

fn status(when: &str, class: &str, value: u64) -> MetricRow {
    row(when, "http", "status", class, value)
}

async fn seed(clickhouse: &TestClickhouse, site: &Site, rows: &[MetricRow]) {
    insert_metrics(clickhouse.service.client(), site.id as u64, 1, rows)
        .await
        .unwrap();
}

async fn connect(site: &Site) -> laravel::Result<SiteIntegration> {
    SiteIntegration::factory()
        .for_(SiteIntegration::site, site)
        .create()
        .await
}

async fn viewer(site: &Site) -> laravel::Result<User> {
    member(site, SiteRole::Viewer).await
}

#[laravel::test]
async fn a_viewer_reads_the_period_with_its_gaps_and_the_covered_comparison(app: Application) -> laravel::Result<()> {
    let clickhouse = TestClickhouse::start(&app).await;
    app.travel_to(at(NOW));
    let site = site().await?;
    let integration = connect(&site).await?;
    seed(
        &clickhouse,
        &site,
        &[
            requests("2026-11-27T00:00:00Z", 40),
            requests("2026-11-30T10:00:00Z", 60),
            requests("2026-12-08T10:00:00Z", 100),
            requests("2026-12-09T10:00:00Z", 300),
            row("2026-12-08T10:00:00Z", "http", "bytes", "", 2048),
            row("2026-12-09T10:00:00Z", "http", "visits", "", 25),
            row("2026-12-08T10:00:00Z", "http", "cache", "hit", 30),
            row("2026-12-08T10:00:00Z", "http", "cache", "miss", 10),
            row("2026-12-08T10:00:00Z", "http", "cache", "unknown", 5),
            status("2026-12-08T10:00:00Z", "2xx", 370),
            status("2026-12-08T10:00:00Z", "5xx", 27),
            status("2026-12-08T10:00:00Z", "521", 7),
            row("2026-12-08T10:00:00Z", "security", "action", "block", 4),
        ],
    )
    .await;

    app.get(format!("/sites/{}/cloudflare?period=7d", site.id))
        .acting_as(&viewer(&site).await?)
        .await
        .assert_inertia()
        .component("Dashboard/Cloudflare")
        .equals("period.from", "2026-12-04")
        .equals("integration.zoneName", &integration.config.zone_name)
        .missing("integration.credentials")
        .equals("integration.credentialHint", &integration.credential_hint)
        .missing("stats")
        .load_deferred_props()
        .await
        .equals("stats.kpis.requests.value", 400)
        .equals("stats.kpis.requests.previous", 100)
        .equals("stats.kpis.bytes.value", 2048)
        .equals("stats.kpis.visits.value", 25)
        .equals("stats.kpis.visits.previous", Value::Null)
        .equals("stats.pulsametVisits", 0)
        .equals("stats.series.5.visits", 25)
        .equals("stats.series.4.visits", Value::Null)
        .equals("stats.kpis.cache.hits", 30)
        .equals("stats.kpis.cache.known", 40)
        .equals("stats.kpis.cache.rate", 0.75)
        .equals("stats.kpis.blocked.value", 4)
        .has_count("stats.series", 7)
        .equals("stats.series.0.requests", Value::Null)
        .equals("stats.series.4.requests", 100)
        .equals("stats.series.5.requests", 300)
        .equals("stats.classes.0.value", "2xx")
        .equals("stats.classes.1.value", "5xx")
        .equals("stats.codes.0.value", "521")
        .equals("stats.codes.0.requests", 7);

    Ok(())
}

#[laravel::test]
async fn the_previous_period_is_not_compared_when_the_history_does_not_cover_it(
    app: Application,
) -> laravel::Result<()> {
    let clickhouse = TestClickhouse::start(&app).await;
    app.travel_to(at(NOW));
    let site = site().await?;
    connect(&site).await?;
    seed(&clickhouse, &site, &[requests("2026-12-09T10:00:00Z", 300)]).await;

    app.get(format!("/sites/{}/cloudflare?period=7d", site.id))
        .acting_as(&viewer(&site).await?)
        .await
        .assert_inertia()
        .load_deferred_props()
        .await
        .equals("stats.kpis.requests.value", 300)
        .equals("stats.kpis.requests.previous", Value::Null)
        .equals("stats.kpis.blocked.value", Value::Null)
        .equals("stats.kpis.cache.rate", Value::Null);

    Ok(())
}

#[laravel::test]
async fn a_site_never_connected_shows_no_statistics_and_a_stranger_is_refused(app: Application) -> laravel::Result<()> {
    let _clickhouse = TestClickhouse::start(&app).await;
    let site = site().await?;
    let other = Site::factory().create().await?;
    let stranger = member(&other, SiteRole::Manager).await?;
    let viewer = viewer(&site).await?;

    app.get(format!("/sites/{}/cloudflare", site.id))
        .acting_as(&viewer)
        .await
        .assert_inertia()
        .component("Dashboard/Cloudflare")
        .equals("integration", Value::Null)
        .equals("sites.0.cloudflare", false)
        .load_deferred_props()
        .await
        .equals("stats", Value::Null);

    app.get(format!("/sites/{}/cloudflare", site.id))
        .acting_as(&stranger)
        .await
        .assert_not_found();

    connect(&site).await?;
    app.get(format!("/sites/{}/overview", site.id))
        .acting_as(&viewer)
        .await
        .assert_inertia()
        .equals("sites.0.cloudflare", true);

    Ok(())
}

async fn incident_on(site: &Site) -> laravel::Result<(Monitor, MonitorIncident)> {
    let mut monitor = Monitor::factory().create().await?;
    update!(monitor { site_id: Some(site.id) }).await?;
    let incident = create!(MonitorIncident {
        monitor_id: monitor.id,
        first_failure_at: at("2026-12-10T10:00:00Z"),
        confirmed_at: at("2026-12-10T10:00:00Z"),
        ended_at: Some(at("2026-12-10T10:30:00Z")),
        end_reason: Some("recovered"),
        error_category: "unexpected_status",
        attempts: 3,
        down_notified: true,
        imported: false,
    })
    .await?;

    Ok((monitor, incident))
}

fn impact_url(monitor: &Monitor, incident: &MonitorIncident) -> String {
    format!("/monitors/{}/incidents/{}/impact", monitor.id, incident.id)
}

#[laravel::test]
async fn an_incident_page_lists_what_cloudflare_returned_during_the_outage(app: Application) -> laravel::Result<()> {
    let clickhouse = TestClickhouse::start(&app).await;
    let site = site().await?;
    connect(&site).await?;
    let (monitor, incident) = incident_on(&site).await?;
    seed(
        &clickhouse,
        &site,
        &[
            requests("2026-12-10T10:00:00Z", 900),
            status("2026-12-10T10:00:00Z", "5xx", 650),
            status("2026-12-10T10:00:00Z", "521", 600),
            status("2026-12-10T10:05:00Z", "5xx", 700),
            status("2026-12-10T10:05:00Z", "521", 640),
            status("2026-12-10T09:30:00Z", "5xx", 9),
            status("2026-12-10T10:45:00Z", "5xx", 9),
        ],
    )
    .await;

    app.get(impact_url(&monitor, &incident))
        .acting_as(&viewer(&site).await?)
        .await
        .assert_inertia()
        .component("Monitoring/Impact")
        .missing("cloudflare")
        .load_deferred_props()
        .await
        .equals("cloudflare.available", true)
        .has_count("cloudflare.slots", 6)
        .equals("cloudflare.during.errors5xx", 1350)
        .equals("cloudflare.during.errors52x", 1240)
        .equals("cloudflare.series.errors5xx.reference", Value::Null)
        .satisfies("cloudflare.facts.0", |fact: String| {
            fact.contains("1\u{a0}240 erreurs 521") && !fact.contains("attaque")
        });

    Ok(())
}

#[laravel::test]
async fn the_incident_reference_averages_the_same_slots_of_the_previous_weeks(app: Application) -> laravel::Result<()> {
    let clickhouse = TestClickhouse::start(&app).await;
    let site = site().await?;
    connect(&site).await?;
    let (monitor, incident) = incident_on(&site).await?;
    seed(
        &clickhouse,
        &site,
        &[
            requests("2026-11-12T08:00:00Z", 1),
            requests("2026-11-26T10:00:00Z", 40),
            requests("2026-11-19T10:05:00Z", 60),
            requests("2026-12-10T10:00:00Z", 10),
            row("2026-12-10T10:00:00Z", "http", "visits", "", 4),
        ],
    )
    .await;

    app.get(impact_url(&monitor, &incident))
        .acting_as(&viewer(&site).await?)
        .await
        .assert_inertia()
        .load_deferred_props()
        .await
        .equals("cloudflare.series.requests.values.2", 10)
        .equals("cloudflare.series.visits.values.2", 4)
        .equals("cloudflare.during.visits", 4)
        .equals("cloudflare.series.requests.reference.2", 50.0)
        .equals("cloudflare.series.requests.reference.1", Value::Null);

    Ok(())
}

#[laravel::test]
async fn the_monitor_page_shows_the_origin_latency_measured_by_cloudflare(app: Application) -> laravel::Result<()> {
    let clickhouse = TestClickhouse::start(&app).await;
    app.travel_to(at(NOW));
    let site = site().await?;
    connect(&site).await?;
    let (monitor, _) = incident_on(&site).await?;
    let latency = |when: &str, p50: u64, p95: u64, count: u64| {
        [
            row(when, "http", "origin_p50", "", p50),
            row(when, "http", "origin_p95", "", p95),
            row(when, "http", "origin_requests", "", count),
        ]
    };
    let rows: Vec<MetricRow> = [
        latency("2026-12-10T10:00:00Z", 100, 400, 10),
        latency("2026-12-10T10:05:00Z", 200, 700, 30),
    ]
    .concat();
    seed(&clickhouse, &site, &rows).await;

    app.get(format!("/monitors/{}", monitor.id))
        .acting_as(&viewer(&site).await?)
        .await
        .assert_inertia()
        .component("Monitoring/Show")
        .missing("realUserLatency")
        .load_deferred_props()
        .await
        .has_count("realUserLatency", 1)
        .equals("realUserLatency.0.p50", 175)
        .equals("realUserLatency.0.p95", 625)
        .equals("realUserLatency.0.requests", 40);

    Ok(())
}

#[laravel::test]
async fn the_monitor_page_has_no_origin_latency_without_cloudflare(app: Application) -> laravel::Result<()> {
    let _clickhouse = TestClickhouse::start(&app).await;
    app.travel_to(at(NOW));
    let site = site().await?;
    let (monitor, _) = incident_on(&site).await?;

    app.get(format!("/monitors/{}", monitor.id))
        .acting_as(&viewer(&site).await?)
        .await
        .assert_inertia()
        .load_deferred_props()
        .await
        .equals("realUserLatency", Value::Null);

    Ok(())
}
