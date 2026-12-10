mod support;

use std::sync::{Arc, Mutex};

use app::cloudflare::{self, sync};
use app::jobs::DeleteSiteEvents;
use app::models::{
    ChannelSettings, ChannelType, Installation, IntegrationStatus, Monitor, NotificationChannel, OutboxMessage, Site,
    SiteIntegration, SiteRole, User,
};
use app::monitoring::discord;
use laravel::http::client::{self, Request};
use laravel::model::{create, update};
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use pulsamet_cloudflare::{MetricRow, Total, insert_metrics, series, totals};
use serde_json::{Value, json};
use support::{TestClickhouse, member};

const TOKEN: &str = "cf-test-token-0123456789abcdefABCDEF";
const NEW_TOKEN: &str = "cf-other-token-0123456789abcdefXYZ";
const ZONE_ID: &str = "0123456789abcdef0123456789abcdef";

/// Ce que le faux Cloudflare répond, modifiable pendant un test.
#[derive(Clone)]
struct Mode {
    /// Réponse de l'API REST des zones.
    zones_status: u16,
    zone_name: Option<&'static str>,
    free: bool,
    graphql: Graphql,
}

#[derive(Clone, Copy, PartialEq)]
enum Graphql {
    Ok,
    Unauthorized,
    RateLimited,
    Unavailable,
    /// Le dataset de sécurité répond par une erreur, le trafic HTTP est lu.
    SecurityError,
}

impl Mode {
    fn new(zone_name: &'static str) -> Arc<Mutex<Self>> {
        Arc::new(Mutex::new(Self {
            zones_status: 200,
            zone_name: Some(zone_name),
            free: false,
            graphql: Graphql::Ok,
        }))
    }
}

fn dataset(fields: &[&str]) -> Value {
    json!({
        "enabled": true,
        "availableFields": fields,
        "maxDuration": 86_400,
        "notOlderThan": 2_678_400,
        "maxPageSize": 10_000,
    })
}

fn settings(free: bool) -> Value {
    let http = dataset(&[
        "count",
        "dimensions_clientRequestHTTPHost",
        "dimensions_requestSource",
        "dimensions_datetimeFiveMinutes",
        "dimensions_datetimeHour",
        "dimensions_cacheStatus",
        "dimensions_edgeResponseStatus",
        "dimensions_clientCountryName",
        "sum_edgeResponseBytes",
        "sum_visits",
        "quantiles_originResponseDurationMsP50",
        "quantiles_originResponseDurationMsP95",
    ]);
    let events = dataset(&["clientRequestHTTPHost", "action", "datetime"]);
    let groups = if free {
        Value::Null
    } else {
        dataset(&[
            "count",
            "dimensions_clientRequestHTTPHost",
            "dimensions_action",
            "dimensions_datetimeFiveMinutes",
        ])
    };

    json!({ "data": { "viewer": { "zones": [{ "settings": {
        "httpRequestsAdaptiveGroups": http,
        "firewallEventsAdaptive": events,
        "firewallEventsAdaptiveGroups": groups,
    } }] } }, "errors": null })
}

fn zone_data(nodes: Value) -> Value {
    json!({ "data": { "viewer": { "zones": [nodes] } }, "errors": null })
}

fn traffic() -> Value {
    let five = |minute: &str| format!("2026-12-10T10:{minute}:00Z");
    zone_data(json!({
        "requests": [
            { "count": 120, "sum": { "edgeResponseBytes": 4096, "visits": 90 }, "dimensions": { "datetimeFiveMinutes": five("00") } },
            { "count": 80, "sum": { "edgeResponseBytes": 1024, "visits": 60 }, "dimensions": { "datetimeFiveMinutes": five("05") } },
        ],
        "cache": [
            { "count": 150, "dimensions": { "datetimeFiveMinutes": five("00"), "cacheStatus": "hit" } },
            { "count": 50, "dimensions": { "datetimeFiveMinutes": five("05"), "cacheStatus": "miss" } },
        ],
        "status": [
            { "count": 190, "dimensions": { "datetimeFiveMinutes": five("00"), "edgeResponseStatus": 200 } },
            { "count": 6, "dimensions": { "datetimeFiveMinutes": five("00"), "edgeResponseStatus": 521 } },
            { "count": 4, "dimensions": { "datetimeFiveMinutes": five("05"), "edgeResponseStatus": 503 } },
        ],
        "country": [
            { "count": 200, "dimensions": { "datetimeHour": "2026-12-10T10:00:00Z", "clientCountryName": "FR" } },
        ],
        "latency": [
            { "count": 50, "quantiles": { "originResponseDurationMsP50": 200, "originResponseDurationMsP95": 900 }, "dimensions": { "datetimeFiveMinutes": five("05") } },
        ],
    }))
}

fn security(free: bool) -> Value {
    if free {
        let event = |at: &str| json!({ "action": "block", "datetime": at });
        zone_data(json!({ "security": [
            event("2026-12-10T10:01:00Z"),
            event("2026-12-10T10:02:00Z"),
            event("2026-12-10T10:06:00Z"),
        ] }))
    } else {
        zone_data(json!({ "security": [
            { "count": 3, "dimensions": { "datetimeFiveMinutes": "2026-12-10T10:00:00Z", "action": "block" } },
        ] }))
    }
}

fn fake(mode: &Arc<Mutex<Mode>>) -> client::HttpFake {
    let zones = Arc::clone(mode);
    let graphql = Arc::clone(mode);

    client::fake()
        .with("api.cloudflare.com/client/v4/zones*", move |request: &Request| {
            let mode = zones.lock().unwrap().clone();
            if mode.zones_status != 200 {
                return client::response()
                    .status(mode.zones_status)
                    .json(json!({ "success": false, "errors": [{ "code": 10000 }], "result": null }));
            }
            let zone = mode
                .zone_name
                .map(|name| json!({ "id": ZONE_ID, "name": name, "plan": { "name": "Free Website" } }));
            let result = if request.url().contains("?name=") {
                json!(zone.into_iter().collect::<Vec<_>>())
            } else {
                zone.unwrap_or(Value::Null)
            };

            client::response().json(json!({ "success": true, "errors": [], "result": result }))
        })
        .with("api.cloudflare.com/client/v4/graphql", move |request: &Request| {
            let mode = graphql.lock().unwrap().clone();
            let query = request.data()["query"].as_str().unwrap_or_default().to_owned();
            let is_settings = query.starts_with("query Settings");

            match mode.graphql {
                Graphql::Unauthorized => return client::response().status(401).json(json!({ "errors": [] })),
                Graphql::RateLimited if !is_settings => {
                    return client::response()
                        .status(429)
                        .header("retry-after", "180")
                        .json(json!({}));
                }
                Graphql::Unavailable if !is_settings => return client::response().status(503).json(json!({})),
                _ => {}
            }

            let body = if is_settings {
                settings(mode.free)
            } else if query.starts_with("query Http") {
                traffic()
            } else if mode.graphql == Graphql::SecurityError {
                json!({
                    "data": { "viewer": { "zones": [{ "security": null }] } },
                    "errors": [{ "message": "internal error", "path": ["viewer", "zones", 0, "security"] }],
                })
            } else {
                security(mode.free)
            };

            client::response().json(body)
        })
}

async fn site_on(domain: &str, extra: &[&str]) -> laravel::Result<Site> {
    if Installation::query().count().await? == 0 {
        Installation::factory().create().await?;
    }
    let site = create!(Site {
        name: "Mon site",
        domain,
        public_id: Site::new_public_id(),
    })
    .await?;
    for domain in extra {
        create!(site.domains() { domain: *domain }).await?;
    }

    Ok(site)
}

fn path(site: &Site, resource: &str) -> String {
    format!("/sites/{}/{resource}", site.id)
}

async fn integration(site: &Site) -> laravel::Result<SiteIntegration> {
    Ok(SiteIntegration::first_where(SiteIntegration::site_id.eq(site.id))
        .await?
        .expect("an integration"))
}

async fn connect(app: &Application, site: &Site) -> laravel::Result<()> {
    let manager = member(site, SiteRole::Manager).await?;
    app.post(path(site, "cloudflare-connection"))
        .acting_as(&manager)
        .from(&path(site, "edit"))
        .form([("token", TOKEN)])
        .await
        .assert_redirect_back_without_errors();

    Ok(())
}

async fn run_sync(clickhouse: &TestClickhouse) -> laravel::Result<usize> {
    sync::sync_due(&clickhouse.service, 90).await
}

async fn all_totals(clickhouse: &TestClickhouse, site: &Site) -> Vec<Total> {
    totals(clickhouse.service.client(), site.id as u64, 0, 4_000_000_000)
        .await
        .unwrap()
}

fn total(totals: &[Total], metric: &str, dimension: &str) -> Option<u64> {
    totals
        .iter()
        .find(|total| total.metric == metric && total.dimension == dimension)
        .map(|total| total.value)
}

fn graphql_queries(http: &client::HttpFake) -> Vec<String> {
    http.sent()
        .iter()
        .filter(|request| request.url().ends_with("/graphql"))
        .map(|request| request.data()["query"].as_str().unwrap_or_default().to_owned())
        .collect()
}

#[laravel::test]
async fn a_manager_connects_a_zone_and_the_token_is_never_shown_again(app: Application) -> laravel::Result<()> {
    let mode = Mode::new("aipix.fr");
    let http = fake(&mode);
    let site = site_on("hinai.aipix.fr", &[]).await?;
    let manager = member(&site, SiteRole::Manager).await?;

    app.post(path(&site, "cloudflare-check"))
        .acting_as(&manager)
        .from(&path(&site, "edit"))
        .form([("token", TOKEN)])
        .await
        .assert_redirect_back_without_errors()
        .assert_session_where("cloudflareCheck", |report: Value| {
            report["zone"]["name"] == "aipix.fr"
                && report["zone"]["plan"] == "Free Website"
                && report["coveredHosts"] == json!(["hinai.aipix.fr", "www.hinai.aipix.fr"])
                && report["historyDays"] == 31
                && report["metrics"].as_array().is_some_and(|metrics| metrics.len() == 6)
        });
    assert_eq!(SiteIntegration::query().count().await?, 0);

    connect(&app, &site).await?;

    let saved = integration(&site).await?;
    assert_eq!(saved.status, IntegrationStatus::Syncing);
    assert_eq!(saved.generation, 1);
    assert_eq!(saved.credential_hint.as_deref(), Some("CDEF"));
    assert_eq!(saved.config.zone_id, ZONE_ID);
    assert!(saved.next_sync_at.is_some());

    let page = app
        .get(path(&site, "edit"))
        .acting_as(&manager)
        .await
        .assert_dont_see(TOKEN)
        .assert_inertia();
    page.equals("cloudflare.status", "synchronisation")
        .equals("cloudflare.credentialHint", "CDEF")
        .equals("cloudflare.zoneName", "aipix.fr");

    assert!(
        http.sent()
            .iter()
            .all(|request| request.url().starts_with("https://api.cloudflare.com/client/v4/"))
    );
    http.assert_not_sent(|request| {
        request.data()["query"]
            .as_str()
            .is_some_and(|query| query.contains("mutation"))
    });

    Ok(())
}

#[laravel::test]
async fn a_rejected_token_a_missing_zone_or_a_foreign_domain_cannot_connect(app: Application) -> laravel::Result<()> {
    let mode = Mode::new("aipix.fr");
    let _http = fake(&mode);
    let site = site_on("hinai.aipix.fr", &[]).await?;
    let foreign = site_on("monaipix.fr", &[]).await?;
    let manager = member(&site, SiteRole::Manager).await?;
    let foreign_manager = member(&foreign, SiteRole::Manager).await?;
    let attempt = |site: &Site, user: &User| {
        app.post(path(site, "cloudflare-connection"))
            .acting_as(user)
            .from(&path(site, "edit"))
            .form([("token", TOKEN)])
    };

    for status in [401, 403] {
        mode.lock().unwrap().zones_status = status;
        attempt(&site, &manager).await.assert_invalid(&["token"]);
    }

    {
        let mut mode = mode.lock().unwrap();
        mode.zones_status = 200;
        mode.zone_name = None;
    }
    attempt(&site, &manager).await.assert_invalid(&["zone_id"]);

    mode.lock().unwrap().zone_name = Some("aipix.fr");
    attempt(&foreign, &foreign_manager)
        .await
        .assert_invalid_messages(&[("token", "Aucun domaine de ce site n'appartient à la zone aipix.fr")]);

    assert_eq!(SiteIntegration::query().count().await?, 0);

    Ok(())
}

#[laravel::test]
async fn the_zone_filter_follows_the_domains_of_the_site(app: Application) -> laravel::Result<()> {
    let mode = Mode::new("aipix.fr");
    let http = fake(&mode);
    let clickhouse = TestClickhouse::start(&app).await;
    let subdomain = site_on("hinai.aipix.fr", &[]).await?;
    let apex = site_on("aipix.fr", &["localhost"]).await?;
    let wildcard = site_on("docs.aipix.fr", &["*.aipix.fr"]).await?;
    for site in [&subdomain, &apex, &wildcard] {
        connect(&app, site).await?;
    }

    run_sync(&clickhouse).await?;

    let queries = graphql_queries(&http);
    let hosts = |needle: &str| queries.iter().any(|query| query.contains(needle));
    assert!(hosts(
        r#"clientRequestHTTPHost_in: ["hinai.aipix.fr", "www.hinai.aipix.fr"]"#
    ));
    assert!(hosts(r#"clientRequestHTTPHost_in: ["aipix.fr", "www.aipix.fr"]"#));
    assert!(hosts(r#"clientRequestHTTPHost_like: "%.aipix.fr""#));
    let apex_state = cloudflare::state(apex.id).await?.expect("state");
    assert_eq!(apex_state.hostnames, ["aipix.fr", "www.aipix.fr"]);
    assert_eq!(apex_state.ignored_hosts, ["localhost"]);

    app.post(path(&wildcard, "cloudflare-check"))
        .acting_as(&member(&wildcard, SiteRole::Manager).await?)
        .from(&path(&wildcard, "edit"))
        .form([("token", TOKEN), ("excluded_hosts", "hinai.aipix.fr")])
        .await
        .assert_session_where("cloudflareCheck", |report: Value| {
            report["coveredHosts"]
                .as_array()
                .is_some_and(|hosts| hosts.contains(&json!("*.aipix.fr")))
                && report["overlappingHosts"] == json!(["aipix.fr"])
        });

    Ok(())
}

#[laravel::test]
async fn a_sync_stores_the_traffic_once_however_often_a_window_is_read(app: Application) -> laravel::Result<()> {
    let mode = Mode::new("aipix.fr");
    let _http = fake(&mode);
    let clickhouse = TestClickhouse::start(&app).await;
    let site = site_on("aipix.fr", &[]).await?;
    connect(&app, &site).await?;

    assert_eq!(run_sync(&clickhouse).await?, 1);
    assert!(sync::request_sync(site.id).await?);
    run_sync(&clickhouse).await?;

    let stored = all_totals(&clickhouse, &site).await;
    assert_eq!(total(&stored, "requests", ""), Some(200));
    assert_eq!(total(&stored, "bytes", ""), Some(5120));
    assert_eq!(total(&stored, "visits", ""), Some(150));
    assert_eq!(total(&stored, "status", "5xx"), Some(10));
    assert_eq!(total(&stored, "status", "521"), Some(6));
    assert_eq!(total(&stored, "cache", "hit"), Some(150));
    assert_eq!(total(&stored, "country", "FR"), Some(200));
    assert_eq!(total(&stored, "origin_p50", ""), Some(200));
    assert_eq!(total(&stored, "origin_requests", ""), Some(50));
    assert_eq!(total(&stored, "action", "block"), Some(3));

    let points = series(
        clickhouse.service.client(),
        site.id as u64,
        "requests",
        0,
        4_000_000_000,
        900,
    )
    .await
    .unwrap();
    assert_eq!(points.len(), 1);
    assert_eq!(points[0].value, 200);

    let saved = integration(&site).await?;
    assert_eq!(saved.status, IntegrationStatus::Active);
    assert!(saved.last_success_at.is_some());
    assert!(saved.datasets.http.covered_until.is_some());
    assert!(saved.datasets.http.backfilled_from.is_some());

    Ok(())
}

#[laravel::test]
async fn a_free_zone_counts_raw_security_events_in_memory(app: Application) -> laravel::Result<()> {
    let mode = Mode::new("aipix.fr");
    mode.lock().unwrap().free = true;
    let http = fake(&mode);
    let clickhouse = TestClickhouse::start(&app).await;
    let site = site_on("aipix.fr", &[]).await?;
    connect(&app, &site).await?;

    run_sync(&clickhouse).await?;

    let queries = graphql_queries(&http);
    assert!(queries.iter().any(|query| query.contains("firewallEventsAdaptive(")));
    assert!(
        queries
            .iter()
            .all(|query| !query.contains("firewallEventsAdaptiveGroups("))
    );
    for forbidden in ["clientIP", "clientRequestPath", "userAgent"] {
        assert!(queries.iter().all(|query| !query.contains(forbidden)));
    }
    let stored = all_totals(&clickhouse, &site).await;
    assert_eq!(total(&stored, "action", "block"), Some(3));
    let action = stored.iter().find(|total| total.metric == "action").unwrap();
    assert!(!action.estimated);

    Ok(())
}

#[laravel::test]
async fn a_failing_dataset_does_not_stop_the_other_one(app: Application) -> laravel::Result<()> {
    let mode = Mode::new("aipix.fr");
    mode.lock().unwrap().graphql = Graphql::SecurityError;
    let _http = fake(&mode);
    let clickhouse = TestClickhouse::start(&app).await;
    let site = site_on("aipix.fr", &[]).await?;
    connect(&app, &site).await?;

    run_sync(&clickhouse).await?;

    let stored = all_totals(&clickhouse, &site).await;
    assert_eq!(total(&stored, "requests", ""), Some(200));
    assert_eq!(total(&stored, "action", "block"), None);
    let saved = integration(&site).await?;
    assert_eq!(saved.status, IntegrationStatus::Active);
    assert!(saved.datasets.http.covered_until.is_some());
    assert!(saved.datasets.security.covered_until.is_none());
    assert_eq!(saved.datasets.security.failures, 1);
    assert_eq!(saved.datasets.http.failures, 0);

    Ok(())
}

#[laravel::test]
async fn a_rate_limit_waits_for_retry_after_and_an_outage_backs_off(app: Application) -> laravel::Result<()> {
    let mode = Mode::new("aipix.fr");
    let http = fake(&mode);
    let clickhouse = TestClickhouse::start(&app).await;
    let site = site_on("aipix.fr", &[]).await?;
    connect(&app, &site).await?;

    mode.lock().unwrap().graphql = Graphql::Unavailable;
    let before = Timestamp::now().as_second();
    run_sync(&clickhouse).await?;

    let down = integration(&site).await?;
    let wait = down.next_sync_at.unwrap().as_second() - before;
    assert!((60..=65).contains(&wait), "waited {wait}");
    assert!(
        down.datasets
            .http
            .last_error
            .as_ref()
            .is_some_and(|error| !error.contains(TOKEN))
    );

    mode.lock().unwrap().graphql = Graphql::RateLimited;
    assert!(sync::request_sync(site.id).await?);
    let sent_before = graphql_queries(&http).len();
    let before = Timestamp::now().as_second();
    run_sync(&clickhouse).await?;

    let limited = integration(&site).await?;
    let wait = limited.next_sync_at.unwrap().as_second() - before;
    assert!((180..=185).contains(&wait), "waited {wait}");
    assert_eq!(limited.status, IntegrationStatus::Syncing);
    assert!(all_totals(&clickhouse, &site).await.is_empty());
    assert_eq!(graphql_queries(&http).len(), sent_before + 1);

    Ok(())
}

#[laravel::test]
async fn a_refused_token_stops_the_sync_and_alerts_the_site_channels_once(app: Application) -> laravel::Result<()> {
    let mode = Mode::new("aipix.fr");
    let _http = fake(&mode);
    let clickhouse = TestClickhouse::start(&app).await;
    let site = site_on("aipix.fr", &[]).await?;
    connect(&app, &site).await?;

    let channel = create!(NotificationChannel {
        name: "Astreinte",
        kind: ChannelType::Discord,
        settings: (ChannelSettings {
            webhook_url: Some("https://discord.com/api/webhooks/1/secret".to_owned()),
            ..ChannelSettings::default()
        }),
        enabled: true,
        is_default: false,
        weekly_digest: false,
    })
    .await?;
    for _ in 0..2 {
        let mut monitor = Monitor::factory().create().await?;
        update!(monitor { site_id: Some(site.id) }).await?;
        monitor.channels().attach(&channel).await?;
    }
    let unrelated = Monitor::factory().create().await?;
    unrelated.channels().attach(&channel).await?;

    mode.lock().unwrap().graphql = Graphql::Unauthorized;
    run_sync(&clickhouse).await?;

    let refused = integration(&site).await?;
    assert_eq!(refused.status, IntegrationStatus::NeedsReconnect);
    assert!(refused.next_sync_at.is_none());
    assert!(
        refused
            .datasets
            .http
            .last_error
            .as_ref()
            .is_some_and(|error| !error.contains(TOKEN))
    );
    assert_eq!(run_sync(&clickhouse).await?, 0);

    let alerts = OutboxMessage::query().get().await?;
    assert_eq!(alerts.len(), 1);
    let alert = &alerts[0];
    assert_eq!(alert.event_type, "integration.disconnected");
    assert!(alert.monitor_id.is_none());
    assert_eq!(alert.payload["site"]["id"], site.id);
    assert!(!alert.payload.to_string().contains(TOKEN));
    let embed = &discord::alert(&alert.payload)["embeds"][0];
    assert!(
        embed["title"]
            .as_str()
            .is_some_and(|title| title.contains("Connexion Cloudflare à refaire"))
    );

    let manager = member(&site, SiteRole::Manager).await?;
    mode.lock().unwrap().graphql = Graphql::Ok;
    app.put(path(&site, "cloudflare-connection"))
        .acting_as(&manager)
        .from(&path(&site, "edit"))
        .form([("token", NEW_TOKEN)])
        .await
        .assert_redirect_back_without_errors();
    let replaced = integration(&site).await?;
    assert_eq!(replaced.generation, refused.generation + 1);
    assert_eq!(replaced.status, IntegrationStatus::Syncing);
    assert_eq!(replaced.credential_hint.as_deref(), Some("fXYZ"));

    Ok(())
}

#[laravel::test]
async fn a_sync_started_before_a_token_change_writes_nothing(app: Application) -> laravel::Result<()> {
    let mode = Mode::new("aipix.fr");
    let _http = fake(&mode);
    let clickhouse = TestClickhouse::start(&app).await;
    let site = site_on("aipix.fr", &[]).await?;
    connect(&app, &site).await?;
    let manager = member(&site, SiteRole::Manager).await?;

    let claimed = sync::claim(4, Timestamp::now()).await?;
    assert_eq!(claimed.len(), 1);
    app.put(path(&site, "cloudflare-connection"))
        .acting_as(&manager)
        .from(&path(&site, "edit"))
        .form([("token", NEW_TOKEN)])
        .await
        .assert_redirect_back_without_errors();
    for stale in claimed {
        sync::sync(stale, &clickhouse.service, 90).await?;
    }

    assert!(all_totals(&clickhouse, &site).await.is_empty());
    let saved = integration(&site).await?;
    assert_eq!(saved.generation, 2);
    assert!(saved.datasets.http.covered_until.is_none());
    assert!(saved.last_success_at.is_none());

    Ok(())
}

#[laravel::test]
async fn disconnecting_keeps_the_data_until_it_is_deleted(app: Application) -> laravel::Result<()> {
    let mode = Mode::new("aipix.fr");
    let _http = fake(&mode);
    let clickhouse = TestClickhouse::start(&app).await;
    let site = site_on("aipix.fr", &[]).await?;
    connect(&app, &site).await?;
    run_sync(&clickhouse).await?;
    let manager = member(&site, SiteRole::Manager).await?;

    app.delete(path(&site, "cloudflare-connection"))
        .acting_as(&manager)
        .await
        .assert_redirect();

    let saved = integration(&site).await?;
    assert!(saved.credentials.is_none() && saved.credential_hint.is_none());
    assert_eq!(saved.status, IntegrationStatus::Disconnected);
    assert_eq!(run_sync(&clickhouse).await?, 0);
    assert_eq!(total(&all_totals(&clickhouse, &site).await, "requests", ""), Some(200));
    let state = cloudflare::state(site.id).await?.expect("state");
    assert!(!state.connected);

    app.delete(path(&site, "cloudflare-history"))
        .acting_as(&manager)
        .await
        .assert_redirect();

    assert!(all_totals(&clickhouse, &site).await.is_empty());
    assert!(integration(&site).await?.datasets.http.covered_until.is_none());

    Ok(())
}

#[laravel::test]
async fn deleting_a_site_removes_only_its_cloudflare_metrics(app: Application) -> laravel::Result<()> {
    let clickhouse = TestClickhouse::start(&app).await;
    let site = site_on("aipix.fr", &[]).await?;
    let other = site_on("autre.fr", &[]).await?;
    let row = MetricRow {
        bucket: 1_796_896_800,
        dataset: "http",
        metric: "requests",
        dimension: String::new(),
        value: 5,
        estimated: true,
    };
    for site in [&site, &other] {
        insert_metrics(
            clickhouse.service.client(),
            site.id as u64,
            1,
            std::slice::from_ref(&row),
        )
        .await
        .unwrap();
    }

    app.job(DeleteSiteEvents { site_id: site.id }).await.assert_succeeded();

    assert!(all_totals(&clickhouse, &site).await.is_empty());
    assert_eq!(total(&all_totals(&clickhouse, &other).await, "requests", ""), Some(5));

    Ok(())
}

#[laravel::test]
async fn only_managers_of_the_site_may_configure_cloudflare(app: Application) -> laravel::Result<()> {
    let mode = Mode::new("aipix.fr");
    let _http = fake(&mode);
    let site = site_on("aipix.fr", &[]).await?;
    let elsewhere = site_on("autre.fr", &[]).await?;
    connect(&app, &site).await?;
    let viewer = member(&site, SiteRole::Viewer).await?;
    let stranger = member(&elsewhere, SiteRole::Manager).await?;

    let requests = [
        ("POST", "cloudflare-check"),
        ("POST", "cloudflare-connection"),
        ("PUT", "cloudflare-connection"),
        ("DELETE", "cloudflare-connection"),
        ("POST", "cloudflare-sync"),
        ("DELETE", "cloudflare-history"),
    ];
    for (method, resource) in requests {
        let url = path(&site, resource);
        let send = |user| match method {
            "POST" => app.post(&url).acting_as(user).form([("token", TOKEN)]),
            "PUT" => app.put(&url).acting_as(user).form([("token", TOKEN)]),
            _ => app.delete(&url).acting_as(user),
        };

        send(&viewer).await.assert_forbidden();
        send(&stranger).await.assert_not_found();
    }

    assert_eq!(integration(&site).await?.status, IntegrationStatus::Syncing);

    Ok(())
}
