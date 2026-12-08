mod support;

#[path = "../crates/kuma/tests/common/mod.rs"]
mod kuma;

use app::config::monitoring::Monitoring;
use app::models::{
    ChannelType, ImportBatch, ImportItem, MaintenanceWindow, Monitor, MonitorState, NotificationChannel, StatusPage,
    User,
};
use app::monitoring::imports::{self, Selection, Summary, status};
use kuma::{EXPORT_1_23, SCHEMA_1_23, SECRETS, TempDb};
use laravel::db;
use laravel::http::client::Attachment;
use laravel::testing::prelude::*;
use serde_json::json;
use support::TestClickhouse;

fn settings() -> Monitoring {
    laravel::config().section::<Monitoring>().clone()
}

fn stored_file(batch: &ImportBatch) -> std::path::PathBuf {
    laravel::config()
        .app
        .storage_path("app/monitor-imports")
        .join(batch.id.to_string())
}

async fn analyse(db: &TempDb, admin: &User) -> laravel::Result<ImportBatch> {
    imports::analyse(db.path(), "kuma-backup", admin).await
}

fn json_backup() -> TempDb {
    TempDb::with_bytes(EXPORT_1_23)
}

/// Tout ce qui est compatible, comme le ferait un utilisateur qui coche tout.
fn everything(batch: &ImportBatch, history: bool) -> Selection {
    let ids = |section: &str| -> Vec<i64> {
        batch.report[section]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|entry| entry["compatible"].as_bool().unwrap_or(true))
            .filter_map(|entry| entry["source_id"].as_i64())
            .collect()
    };

    Selection {
        monitors: ids("monitors"),
        channels: ids("channels"),
        maintenances: ids("maintenances"),
        status_pages: ids("status_pages"),
        history,
    }
}

async fn confirm(batch: &mut ImportBatch, history: bool, clickhouse: &TestClickhouse) -> laravel::Result<Summary> {
    let selection = everything(batch, history);

    Ok(imports::confirm(batch, selection, &settings(), &clickhouse.service)
        .await?
        .expect("batch confirmable"))
}

async fn imported_checks(clickhouse: &TestClickhouse) -> u64 {
    clickhouse
        .service
        .client()
        .query("SELECT count() FROM monitor_checks FINAL WHERE origin = 'imported'")
        .fetch_one::<u64>()
        .await
        .unwrap()
}

#[laravel::test]
async fn the_stored_report_holds_no_secret(_app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let db = json_backup();

    let batch = analyse(&db, &admin).await?;

    assert_eq!(batch.status, status::ANALYSED);
    let reloaded = ImportBatch::find(batch.id).await?.expect("batch");
    let stored = reloaded.report.to_string();
    for secret in SECRETS {
        assert!(!stored.contains(secret), "le secret « {secret} » est dans le rapport");
    }
    assert!(stored.contains("API publique"));
    assert!(
        imports::report_document(&reloaded)
            .await?
            .to_string()
            .contains("API publique")
    );

    std::fs::remove_file(stored_file(&batch)).ok();

    Ok(())
}

#[laravel::test]
async fn an_unreadable_file_is_recorded_as_failed_without_keeping_it(_app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let db = TempDb::with_bytes(b"ceci n'est pas une sauvegarde");

    let batch = analyse(&db, &admin).await?;

    assert_eq!(batch.status, status::FAILED);
    assert!(batch.error.is_some());
    assert!(!stored_file(&batch).exists());

    Ok(())
}

#[laravel::test]
async fn confirming_creates_inactive_objects_that_keep_their_settings(app: Application) -> laravel::Result<()> {
    let clickhouse = TestClickhouse::start(&app).await;
    let admin = User::factory().admin().create().await?;
    let db = json_backup();
    let mut batch = analyse(&db, &admin).await?;

    let summary = confirm(&mut batch, false, &clickhouse).await?;

    assert_eq!(batch.status, status::IMPORTED);
    assert!(!stored_file(&batch).exists());
    assert!(summary.created > 0);

    let monitors = Monitor::query().get().await?;
    assert!(!monitors.is_empty());
    assert!(monitors.iter().all(|monitor| {
        !monitor.enabled
            && monitor.state == MonitorState::Paused
            && monitor.next_check_at.is_none()
            && monitor.import_batch_id == Some(batch.id)
    }));

    let parsed = pulsamet_kuma::parse_json(EXPORT_1_23).unwrap();
    for monitor in &monitors {
        let source = parsed
            .monitors
            .iter()
            .find(|source| source.name == monitor.name)
            .expect("source monitor");
        assert_eq!(
            monitor.target().as_ref(),
            source.target.as_ref().ok(),
            "{}",
            monitor.name
        );
    }

    let channels = NotificationChannel::query().get().await?;
    assert!(!channels.is_empty());
    assert!(channels.iter().all(|channel| !channel.enabled && !channel.is_default));
    let webhook = channels
        .iter()
        .find(|channel| channel.kind == ChannelType::Webhook)
        .expect("webhook channel");
    assert!(
        webhook
            .settings
            .signing_secret
            .as_deref()
            .is_some_and(|secret| secret.starts_with("whsec_"))
    );

    let linked: i64 = db::query!("SELECT COUNT(*) FROM monitor_channels")
        .select_as::<i64>()
        .await?
        .pop()
        .unwrap_or(0);
    assert!(linked > 0);

    Ok(())
}

#[laravel::test]
async fn replaying_the_same_backup_creates_no_duplicate(app: Application) -> laravel::Result<()> {
    let clickhouse = TestClickhouse::start(&app).await;
    let admin = User::factory().admin().create().await?;
    let db = json_backup();
    let mut first = analyse(&db, &admin).await?;
    let initial = confirm(&mut first, false, &clickhouse).await?;
    let monitors = Monitor::query().count().await?;
    let channels = NotificationChannel::query().count().await?;

    let mut second = analyse(&db, &admin).await?;
    let replay = confirm(&mut second, false, &clickhouse).await?;

    assert_eq!(replay.created, 0);
    assert_eq!(replay.skipped, initial.created);
    assert_eq!(Monitor::query().count().await?, monitors);
    assert_eq!(NotificationChannel::query().count().await?, channels);

    let removed = Monitor::query().first().await?.expect("monitor");
    let name = removed.name.clone();
    removed.delete().await?;
    let mut third = analyse(&db, &admin).await?;
    let repair = confirm(&mut third, false, &clickhouse).await?;

    assert_eq!(repair.created, 1);
    assert_eq!(Monitor::query().filter(Monitor::name.eq(&name)).count().await?, 1);

    Ok(())
}

#[laravel::test]
async fn a_batch_cannot_be_confirmed_twice(app: Application) -> laravel::Result<()> {
    let clickhouse = TestClickhouse::start(&app).await;
    let admin = User::factory().admin().create().await?;
    let db = json_backup();
    let mut batch = analyse(&db, &admin).await?;
    confirm(&mut batch, false, &clickhouse).await?;

    let selection = everything(&batch, false);
    let again = imports::confirm(&mut batch, selection, &settings(), &clickhouse.service).await?;

    assert!(again.is_none());

    Ok(())
}

#[laravel::test]
async fn rollback_removes_only_what_the_batch_created_with_its_history(app: Application) -> laravel::Result<()> {
    let clickhouse = TestClickhouse::start(&app).await;
    let admin = User::factory().admin().create().await?;
    let native = Monitor::factory().create().await?;
    let channel = NotificationChannel::query().count().await?;
    let db = TempDb::create(SCHEMA_1_23).await;
    let mut batch = analyse(&db, &admin).await?;

    let summary = confirm(&mut batch, true, &clickhouse).await?;

    assert!(summary.checks > 0);
    assert_eq!(imported_checks(&clickhouse).await as usize, summary.checks);
    assert!(MaintenanceWindow::query().count().await? > 0);
    assert!(StatusPage::query().count().await? > 0);
    let published = StatusPage::query()
        .filter(StatusPage::published.eq(true))
        .count()
        .await?;
    assert_eq!(published, 0);

    assert!(imports::rollback(&mut batch, &clickhouse.service).await?);

    assert_eq!(batch.status, status::ROLLED_BACK);
    assert_eq!(Monitor::query().count().await?, 1);
    assert!(Monitor::find(native.id).await?.is_some());
    assert_eq!(NotificationChannel::query().count().await?, channel);
    assert_eq!(MaintenanceWindow::query().count().await?, 0);
    assert_eq!(StatusPage::query().count().await?, 0);
    assert_eq!(imported_checks(&clickhouse).await, 0);
    let created = ImportItem::query()
        .filter(ImportItem::status.eq("created"))
        .count()
        .await?;
    assert_eq!(created, 0);
    assert!(!imports::rollback(&mut batch, &clickhouse.service).await?);

    let mut replay = analyse(&db, &admin).await?;
    let again = confirm(&mut replay, true, &clickhouse).await?;
    assert_eq!(again.created, summary.created);
    assert_eq!(imported_checks(&clickhouse).await as usize, summary.checks);

    Ok(())
}

#[laravel::test]
async fn expired_analyses_lose_their_file(_app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let db = json_backup();
    let batch = analyse(&db, &admin).await?;
    let fresh = analyse(&db, &admin).await?;
    let id = batch.id;
    db::query!("UPDATE monitor_import_batches SET created_at = created_at - INTERVAL '25 hours' WHERE id = {id}")
        .update()
        .await?;

    assert_eq!(imports::purge_expired().await?, 1);

    assert_eq!(
        ImportBatch::find(batch.id).await?.expect("batch").status,
        status::EXPIRED
    );
    assert!(!stored_file(&batch).exists());
    assert!(stored_file(&fresh).exists());
    std::fs::remove_file(stored_file(&fresh)).ok();

    Ok(())
}

#[laravel::test]
async fn administrators_import_a_backup_over_http(app: Application) -> laravel::Result<()> {
    let _clickhouse = TestClickhouse::start(&app).await;
    app::models::Installation::factory().create().await?;
    let admin = User::factory().admin().create().await?;
    let member = User::factory().create().await?;
    let upload = || Attachment::from_path("crates/kuma/tests/fixtures/kuma-1.23-export.json");

    app.get("/monitor-imports").acting_as(&member).await.assert_forbidden();
    app.post("/monitor-imports")
        .acting_as(&member)
        .attach("backup", upload())
        .await
        .assert_forbidden();
    app.post("/monitor-imports")
        .acting_as(&admin)
        .attach("backup", upload())
        .await
        .assert_redirect();
    let batch = ImportBatch::query().first().await?.expect("batch");
    assert_eq!(batch.status, status::ANALYSED);

    let selection = everything(&batch, false);
    let confirmation = format!("/monitor-imports/{}/confirmation", batch.id);
    app.post(&confirmation)
        .acting_as(&member)
        .json(json!({}))
        .await
        .assert_forbidden();
    app.post(&confirmation)
        .acting_as(&admin)
        .json(json!({ "monitors": selection.monitors, "channels": [], "maintenances": [], "status_pages": [] }))
        .await
        .assert_redirect();
    assert!(Monitor::query().count().await? > 0);
    assert!(Monitor::query().get().await?.iter().all(|monitor| !monitor.enabled));
    assert_eq!(
        NotificationChannel::query().count().await?,
        0,
        "only the selection is imported"
    );

    let report = app
        .get(format!("/monitor-imports/{}/report", batch.id))
        .acting_as(&admin)
        .await
        .assert_ok()
        .text();
    assert!(SECRETS.iter().all(|secret| !report.contains(secret)));

    app.post(format!("/monitor-imports/{}/rollback", batch.id))
        .acting_as(&admin)
        .await
        .assert_redirect();
    assert_eq!(Monitor::query().count().await?, 0);

    Ok(())
}
