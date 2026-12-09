mod support;

use app::jobs::CheckNewDomain;
use app::models::{Installation, Monitor, MonitorDomainState, NotificationChannel, Site, SiteRole, StatusPage, User};
use laravel::db;
use laravel::model::{create, update};
use laravel::queue;
use laravel::testing::prelude::*;
use laravel::time::ToSpan;
use pulsamet_monitoring::Auth;
use serde_json::{Value, json};
use support::{TestClickhouse, member, site};

fn http_monitor(site_id: Option<i64>) -> Value {
    json!({
        "name": "API publique",
        "site_id": site_id,
        "type": "http",
        "url": "https://api.example.com/health?token=abc",
        "method": "GET",
        "headers": [{ "name": "X-Api-Key", "value": "header-secret", "sensitive": true }],
        "auth_mode": "bearer",
        "auth_token": "bearer-secret",
        "expected_status": "200-299",
        "interval_seconds": 60,
        "timeout_seconds": 10,
        "max_retries": 2,
        "retry_interval_seconds": 15,
        "domain_check_enabled": true,
    })
}

async fn admin() -> laravel::Result<User> {
    if Installation::query().count().await? == 0 {
        Installation::factory().create().await?;
    }

    User::factory().admin().create().await
}

#[laravel::test]
async fn managers_create_monitors_whose_secrets_never_leave_the_server(app: Application) -> laravel::Result<()> {
    let _clickhouse = TestClickhouse::start(&app).await;
    let site = site().await?;
    let manager = member(&site, SiteRole::Manager).await?;

    app.post("/monitors")
        .acting_as(&manager)
        .json(http_monitor(Some(site.id)))
        .await
        .assert_redirect();

    let monitor = Monitor::first_where(Monitor::name.eq("API publique"))
        .await?
        .expect("monitor");
    let secrets = monitor.decrypted_secrets();
    assert_eq!(
        secrets.auth,
        Auth::Bearer {
            token: "bearer-secret".to_owned()
        }
    );
    assert_eq!(
        secrets.headers.get("X-Api-Key").map(String::as_str),
        Some("header-secret")
    );
    assert_eq!(monitor.registered_domain.as_deref(), Some("example.com"));

    let row: String = db::query!("SELECT secrets FROM monitors")
        .select_as::<String>()
        .await?
        .remove(0);
    assert!(!row.contains("bearer-secret") && !row.contains("header-secret"));

    for path in [
        format!("/monitors/{}", monitor.id),
        format!("/monitors/{}/edit", monitor.id),
        "/monitors".to_owned(),
    ] {
        let body = app.get(&path).acting_as(&manager).await.assert_ok().text();
        assert!(
            !body.contains("bearer-secret") && !body.contains("header-secret"),
            "{path} leaks a secret"
        );
        assert!(
            path.ends_with("/edit") || !body.contains("token=abc"),
            "{path} leaks a sensitive URL parameter"
        );
    }

    Ok(())
}

#[laravel::test]
async fn a_new_domain_is_checked_without_waiting_for_the_schedule(app: Application) -> laravel::Result<()> {
    let queue = queue::fake();
    let site = site().await?;
    let manager = member(&site, SiteRole::Manager).await?;

    app.post("/monitors")
        .acting_as(&manager)
        .json(http_monitor(Some(site.id)))
        .await
        .assert_redirect();
    queue.assert_pushed_where::<CheckNewDomain>(|job| job.domain == "example.com");

    create!(MonitorDomainState {
        domain: "example.org",
        state: "valid",
        checked_at: Some(laravel::now()),
        next_check_at: laravel::now(),
        notified_thresholds: db::Json(Vec::<String>::new()),
    })
    .await?;
    let mut known = http_monitor(Some(site.id));
    known["url"] = json!("https://www.example.org/health");
    app.post("/monitors")
        .acting_as(&manager)
        .json(known)
        .await
        .assert_redirect();
    queue.assert_pushed_times::<CheckNewDomain>(1);

    Ok(())
}

#[laravel::test]
async fn an_update_without_new_secrets_keeps_the_stored_ones(app: Application) -> laravel::Result<()> {
    let site = site().await?;
    let manager = member(&site, SiteRole::Manager).await?;
    app.post("/monitors")
        .acting_as(&manager)
        .json(http_monitor(Some(site.id)))
        .await
        .assert_redirect();
    let monitor = Monitor::first_where(Monitor::name.eq("API publique"))
        .await?
        .expect("monitor");

    let mut changed = http_monitor(Some(site.id));
    changed["name"] = json!("API renommée");
    changed["auth_token"] = json!("");
    changed["headers"] = json!([{ "name": "X-Api-Key", "value": null, "sensitive": true }]);
    app.put(format!("/monitors/{}", monitor.id))
        .acting_as(&manager)
        .json(changed)
        .await
        .assert_redirect();

    let monitor = Monitor::find_or_fail(monitor.id).await?;
    let secrets = monitor.decrypted_secrets();
    assert_eq!(monitor.name, "API renommée");
    assert_eq!(
        secrets.auth,
        Auth::Bearer {
            token: "bearer-secret".to_owned()
        }
    );
    assert_eq!(
        secrets.headers.get("X-Api-Key").map(String::as_str),
        Some("header-secret")
    );
    assert_eq!(
        monitor.config_version, 1,
        "a rename alone does not restart the sequence"
    );

    Ok(())
}

#[laravel::test]
async fn risky_or_unreachable_targets_are_refused(app: Application) -> laravel::Result<()> {
    let site = site().await?;
    let manager = member(&site, SiteRole::Manager).await?;

    let mut post = http_monitor(Some(site.id));
    post["method"] = json!("POST");
    post["interval_seconds"] = json!(45);
    app.post("/monitors")
        .acting_as(&manager)
        .json(post)
        .await
        .assert_invalid(&["accept_side_effects", "interval_seconds"]);

    let mut internal = http_monitor(Some(site.id));
    internal["url"] = json!("http://169.254.169.254/latest/meta-data");
    app.post("/monitors")
        .acting_as(&manager)
        .json(internal)
        .await
        .assert_invalid(&["url", "auth_mode"]);

    let tcp = json!({
        "name": "Base", "site_id": site.id, "type": "tcp", "host": "10.0.0.5", "port": 5432,
        "interval_seconds": 60, "timeout_seconds": 5, "max_retries": 1, "retry_interval_seconds": 15,
    });
    app.post("/monitors")
        .acting_as(&manager)
        .json(tcp)
        .await
        .assert_invalid(&["host"]);
    app.assert_database_count("monitors", 0).await;

    Ok(())
}

#[laravel::test]
async fn managers_pause_a_monitor_for_a_limited_time(app: Application) -> laravel::Result<()> {
    let _clickhouse = TestClickhouse::start(&app).await;
    let site = site().await?;
    let manager = member(&site, SiteRole::Manager).await?;
    let mut monitor = Monitor::factory().create().await?;
    update!(monitor { site_id: Some(site.id) }).await?;

    app.post(format!("/monitors/{}/pause", monitor.id))
        .acting_as(&manager)
        .json(json!({ "minutes": 0 }))
        .await
        .assert_invalid(&["minutes"]);

    app.post(format!("/monitors/{}/pause", monitor.id))
        .acting_as(&manager)
        .json(json!({ "minutes": 30 }))
        .await
        .assert_redirect();
    let paused = Monitor::find(monitor.id).await?.expect("monitor");
    assert!(!paused.enabled);
    let until = paused.paused_until.expect("paused_until");
    assert!(until > app::monitoring::now() + 29.minutes());

    app.post(format!("/monitors/{}/pause", monitor.id))
        .acting_as(&manager)
        .await
        .assert_redirect();
    assert_eq!(Monitor::find(monitor.id).await?.expect("monitor").paused_until, None);

    Ok(())
}

#[laravel::test]
async fn rights_follow_the_site_of_the_monitor(app: Application) -> laravel::Result<()> {
    let _clickhouse = TestClickhouse::start(&app).await;
    let site = site().await?;
    let viewer = member(&site, SiteRole::Viewer).await?;
    let outsider = User::factory().create().await?;
    let mut monitor = Monitor::factory().create().await?;
    update!(monitor { site_id: Some(site.id) }).await?;
    let siteless = Monitor::factory().create().await?;

    app.get(format!("/monitors/{}", monitor.id))
        .acting_as(&viewer)
        .await
        .assert_ok();
    app.get(format!("/monitors/{}/edit", monitor.id))
        .acting_as(&viewer)
        .await
        .assert_forbidden();
    app.post(format!("/monitors/{}/pause", monitor.id))
        .acting_as(&viewer)
        .await
        .assert_forbidden();
    app.get(format!("/monitors/{}", monitor.id))
        .acting_as(&outsider)
        .await
        .assert_not_found();
    app.get(format!("/monitors/{}", siteless.id))
        .acting_as(&viewer)
        .await
        .assert_not_found();
    app.post("/monitors")
        .acting_as(&viewer)
        .json(http_monitor(Some(site.id)))
        .await
        .assert_forbidden();
    app.post("/monitors")
        .acting_as(&viewer)
        .json(http_monitor(None))
        .await
        .assert_forbidden();

    app.get("/monitors")
        .acting_as(&viewer)
        .await
        .assert_inertia()
        .missing("monitors.1")
        .equals("monitors.0.id", monitor.id.to_string().as_str());

    Ok(())
}

#[laravel::test]
async fn the_api_needs_a_personal_token_and_hides_secrets(app: Application) -> laravel::Result<()> {
    let _clickhouse = TestClickhouse::start(&app).await;
    let mut admin = admin().await?;

    app.get("/api/v1/monitors").await.assert_status(401);
    app.post("/api-token")
        .acting_as(&admin)
        .from("/monitors")
        .await
        .assert_redirect_back();
    let hint = User::find_or_fail(admin.id).await?.api_token_hint.expect("token hint");
    assert!(hint.starts_with("pmt_"));
    let token = admin.regenerate_api_token().await?;
    app.get("/api/v1/monitors").token("pmt_wrong").await.assert_status(401);

    let created = app
        .post("/api/v1/monitors")
        .token(&token)
        .json(http_monitor(None))
        .await
        .assert_status(201)
        .json();
    let id = created["data"]["status"]["id"].as_str().expect("id").to_owned();
    assert_eq!(created["data"]["config"]["has_auth_secret"], json!(true));

    let body = app
        .get(format!("/api/v1/monitors/{id}"))
        .token(&token)
        .await
        .assert_ok()
        .text();
    assert!(!body.contains("bearer-secret") && !body.contains("header-secret"));

    app.post(format!("/api/v1/monitors/{id}/pause"))
        .token(&token)
        .await
        .assert_ok()
        .assert_json_path("data.status.displayState", "paused")
        .assert_json_path("data.status.pausedUntil", Value::Null);
    let paused = app
        .post(format!("/api/v1/monitors/{id}/pause"))
        .token(&token)
        .json(json!({ "minutes": 30 }))
        .await
        .assert_ok()
        .json();
    assert!(paused["data"]["status"]["pausedUntil"].is_string());
    app.post(format!("/api/v1/monitors/{id}/pause"))
        .token(&token)
        .json(json!({ "minutes": 0 }))
        .await
        .assert_status(422);
    app.post(format!("/api/v1/monitors/{id}/test"))
        .token(&token)
        .await
        .assert_status(202);
    app.get(format!("/api/v1/monitors/{id}/stats?range=24h"))
        .token(&token)
        .await
        .assert_ok()
        .assert_json_path("data.summary.availability", Value::Null);
    app.post("/api/v1/monitors")
        .token(&token)
        .json(json!({ "name": "" }))
        .await
        .assert_status(422);
    app.delete(format!("/api/v1/monitors/{id}"))
        .token(&token)
        .await
        .assert_status(204);
    app.assert_database_count("monitors", 0).await;

    Ok(())
}

#[laravel::test]
async fn webhook_channels_get_a_signing_secret_shown_once(app: Application) -> laravel::Result<()> {
    let site = site().await?;
    let admin = admin().await?;
    let manager = member(&site, SiteRole::Manager).await?;
    let channel = json!({ "name": "Astreinte", "type": "webhook", "webhook_url": "https://hooks.example.com/pulsamet", "enabled": true });

    app.get("/monitor-channels")
        .acting_as(&manager)
        .await
        .assert_forbidden();
    app.post("/monitor-channels")
        .acting_as(&admin)
        .json(channel)
        .await
        .assert_redirect()
        .assert_session_present("newSigningSecret");

    let stored = NotificationChannel::first_where(NotificationChannel::name.eq("Astreinte"))
        .await?
        .expect("channel");
    let secret = stored.settings.signing_secret.clone().expect("secret");
    assert!(secret.starts_with("whsec_"));
    let body = app.get("/monitor-channels").acting_as(&admin).await.assert_ok().text();
    assert!(!body.contains(&secret) && !body.contains("hooks.example.com/pulsamet"));

    let discord = json!({ "name": "Discord", "type": "discord", "webhook_url": "https://evil.example.com/api/webhooks/1/x", "enabled": true });
    app.post("/monitor-channels")
        .acting_as(&admin)
        .json(discord)
        .await
        .assert_invalid(&["webhook_url"]);
    let private =
        json!({ "name": "Interne", "type": "webhook", "webhook_url": "https://192.168.1.10/hook", "enabled": true });
    app.post("/monitor-channels")
        .acting_as(&admin)
        .json(private)
        .await
        .assert_invalid(&["webhook_url"]);

    Ok(())
}

#[laravel::test]
async fn maintenance_windows_need_a_coherent_schedule(app: Application) -> laravel::Result<()> {
    let admin = admin().await?;
    let monitor = Monitor::factory().create().await?;

    app.post("/maintenance-windows")
        .acting_as(&admin)
        .json(json!({
            "title": "Migration", "kind": "once", "timezone": "Europe/Paris",
            "starts_at": "2026-12-10T22:00", "ends_at": "2026-12-10T21:00", "monitor_ids": [monitor.id],
        }))
        .await
        .assert_invalid(&["ends_at"]);
    app.post("/maintenance-windows")
        .acting_as(&admin)
        .json(json!({
            "title": "Sauvegarde", "kind": "weekly", "timezone": "Europe/Paris", "weekdays": [7],
            "start_time": "23:30", "end_time": "01:00", "monitor_ids": [monitor.id], "active": true,
        }))
        .await
        .assert_redirect();

    app.assert_database_count("monitor_maintenance_targets", 1).await;

    Ok(())
}

#[laravel::test]
async fn status_pages_show_only_public_information(app: Application) -> laravel::Result<()> {
    let _clickhouse = TestClickhouse::start(&app).await;
    let admin = admin().await?;
    let monitor = Monitor::factory().create().await?;
    let page = json!({
        "slug": "etat", "title": "État des services", "published": false,
        "monitors": [{ "monitor_id": monitor.id, "group_name": "Web", "display_name": "Site vitrine" }],
    });
    app.post("/status-pages")
        .acting_as(&admin)
        .json(page.clone())
        .await
        .assert_redirect();

    app.get("/status/etat").await.assert_not_found();

    let mut published = page;
    published["published"] = json!(true);
    app.put("/status-pages/etat")
        .acting_as(&admin)
        .json(published)
        .await
        .assert_redirect();
    create!(app::models::StatusAnnouncement {
        status_page_id: StatusPage::first_where(StatusPage::slug.eq("etat"))
            .await?
            .expect("page")
            .id,
        title: "Lenteurs",
        body: "Nous enquêtons.",
        kind: "incident",
        published_at: app::monitoring::now(),
    })
    .await?;
    app::http::handlers::status_pages::forget("etat").await?;

    let body = app.get("/status/etat").await.assert_ok().text();
    assert!(body.contains("Site vitrine") && body.contains("Lenteurs"));
    assert!(!body.contains(monitor.url.as_deref().unwrap_or_default()));
    assert!(!body.contains(&monitor.name));

    Ok(())
}

#[laravel::test]
async fn a_status_page_can_start_from_the_monitors_of_a_site(app: Application) -> laravel::Result<()> {
    let _clickhouse = TestClickhouse::start(&app).await;
    let site = site().await?;
    let admin = admin().await?;
    let other_site = Site::factory().create().await?;
    let mut active = Monitor::factory().create().await?;
    let mut paused = Monitor::factory().create().await?;
    let mut elsewhere = Monitor::factory().create().await?;
    update!(active { site_id: Some(site.id) }).await?;
    update!(paused {
        site_id: Some(site.id),
        enabled: false
    })
    .await?;
    update!(elsewhere {
        site_id: Some(other_site.id)
    })
    .await?;

    app.get(format!("/status-pages/create?site={}", site.id))
        .acting_as(&admin)
        .await
        .assert_inertia()
        .equals("page.title", site.name.as_str())
        .equals("page.slug", site.name.ascii().slug())
        .has_count("page.monitors", 1)
        .equals("page.monitors.0.monitor_id", active.id.to_string());

    app.get("/status-pages")
        .acting_as(&admin)
        .await
        .assert_inertia()
        .has_count("uncoveredSites", 2);

    Ok(())
}

fn scheduled_task(site_id: i64) -> Value {
    json!({
        "name": "Sauvegarde nocturne",
        "site_id": site_id,
        "type": "heartbeat",
        "interval_seconds": 86400,
        "timeout_seconds": 10,
        "max_retries": 2,
        "retry_interval_seconds": 15,
        "heartbeat_grace_minutes": 30,
    })
}

#[laravel::test]
async fn a_scheduled_task_reports_through_its_secret_address(app: Application) -> laravel::Result<()> {
    let _clickhouse = TestClickhouse::start(&app).await;
    let site = site().await?;
    let manager = member(&site, SiteRole::Manager).await?;
    let viewer = member(&site, SiteRole::Viewer).await?;

    app.post("/monitors")
        .acting_as(&manager)
        .json(scheduled_task(site.id))
        .await
        .assert_redirect();
    let monitor = Monitor::first_where(Monitor::name.eq("Sauvegarde nocturne"))
        .await?
        .expect("monitor");
    let token = monitor.heartbeat_token.clone().expect("token");
    assert_eq!(monitor.heartbeat_grace_seconds, 1800);
    assert_eq!(monitor.max_retries, 0);
    assert!(monitor.next_check_at.expect("next check") > app::monitoring::now() + 24.hours());
    assert_eq!(monitor.last_heartbeat_at, None);

    let page = |user: &User| app.get(format!("/monitors/{}", monitor.id)).acting_as(user);
    assert!(page(&manager).await.assert_ok().text().contains(&token));
    assert!(!page(&viewer).await.assert_ok().text().contains(&token));

    app.get("/heartbeat/inconnu").await.assert_not_found();
    app.get(format!("/heartbeat/{token}")).await.assert_ok();
    let first = Monitor::find(monitor.id).await?.expect("monitor").last_heartbeat_at;
    assert!(first.is_some());

    app.post(format!("/heartbeat/{token}")).await.assert_ok();
    assert!(Monitor::find(monitor.id).await?.expect("monitor").last_heartbeat_at >= first);

    Ok(())
}

#[laravel::test]
async fn a_paused_scheduled_task_ignores_signals(app: Application) -> laravel::Result<()> {
    let mut monitor = Monitor::factory().create().await?;
    update!(monitor {
        kind: app::models::MonitorType::Heartbeat,
        heartbeat_token: Some("jeton-de-test".to_owned()),
        enabled: false,
    })
    .await?;

    app.get("/heartbeat/jeton-de-test").await.assert_ok();

    assert_eq!(
        Monitor::find(monitor.id).await?.expect("monitor").last_heartbeat_at,
        None
    );

    Ok(())
}
