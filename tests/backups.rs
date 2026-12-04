mod support;

use std::path::PathBuf;

use app::backups;
use app::config::pulsamet::Pulsamet;
use app::ingestion;
use app::jobs::CreateBackup;
use app::models::{BackupSetting, Installation, User};
use laravel::process::{self, Invocation};
use laravel::queue;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use support::{FIREFOX, TestClickhouse, page_url, pageview, site};

fn app_with_backup_directory() -> Application {
    let directory = std::env::temp_dir().join(format!("pulsamet-backups-{}", laravel::str::uuid().simple()));

    app::testing::configure()
        .with_env("PULSAMET_BACKUP_PATH", directory.to_string_lossy())
        .create()
}

fn directory() -> PathBuf {
    backups::directory(laravel::config().section::<Pulsamet>())
}

fn fake_postgres() -> process::ProcessFake {
    process::fake()
        .with("pg_dump *", |invocation: &Invocation| {
            let file = invocation
                .arguments()
                .iter()
                .find_map(|argument| argument.to_str()?.strip_prefix("--file="))
                .expect("dump file");
            std::fs::write(file, b"dump").unwrap();

            process::result()
        })
        .with("pg_restore *", "")
        .prevent_stray_processes()
}

async fn collect_and_flush(app: &Application, clickhouse: &TestClickhouse, site: &app::models::Site) {
    app.post("/api/v1/collect")
        .header("content-type", "text/plain")
        .header("user-agent", FIREFOX)
        .body(pageview(site, &page_url(site, "/")))
        .await
        .assert_status(202);
    ingestion::flush(&clickhouse.service).await.unwrap();
}

#[laravel::test(app = app_with_backup_directory)]
async fn only_administrators_manage_backups(app: Application) -> laravel::Result<()> {
    Installation::factory().create().await?;
    let member = User::factory().create().await?;

    app.get("/backups").acting_as(&member).await.assert_status(403);
    app.post("/backups").acting_as(&member).await.assert_status(403);
    app.put("/backups/schedule")
        .acting_as(&member)
        .form([
            ("frequency", "daily"),
            ("time", "03:00"),
            ("weekday", "1"),
            ("timezone", "UTC"),
            ("keep", "7"),
        ])
        .await
        .assert_status(403);

    Ok(())
}

#[laravel::test(app = app_with_backup_directory)]
async fn an_administrator_backs_up_then_restores_the_analytics(app: Application) -> laravel::Result<()> {
    let clickhouse = TestClickhouse::start(&app).await;
    let processes = fake_postgres();
    let admin = User::factory().admin().create().await?;
    let site = site().await?;
    collect_and_flush(&app, &clickhouse, &site).await;

    app.post("/backups")
        .acting_as(&admin)
        .from("/backups")
        .await
        .assert_redirect_back();

    let page = app.get("/backups").acting_as(&admin).await.assert_inertia();
    page.has_count("backups", 1)
        .equals("backups.0.trigger", "manual")
        .equals("backups.0.restorable", true)
        .equals("running", serde_json::Value::Null);
    let id = page
        .prop("backups.0.id")
        .and_then(serde_json::Value::as_str)
        .expect("backup id")
        .to_owned();
    processes.assert_ran_where(|invocation| {
        invocation.program() == "pg_dump"
            && invocation.env("PGPASSWORD").is_some()
            && !invocation.command().contains(":password@")
    });

    collect_and_flush(&app, &clickhouse, &site).await;
    assert_eq!(clickhouse.count("1").await, 2);

    app.post(format!("/backups/{id}/restoration"))
        .acting_as(&admin)
        .from("/backups")
        .form([("confirmation", "oui")])
        .await
        .assert_invalid(&["confirmation"]);
    app.post(format!("/backups/{id}/restoration"))
        .acting_as(&admin)
        .from("/backups")
        .form([("confirmation", id.as_str())])
        .await
        .assert_redirect_back_without_errors();

    assert_eq!(clickhouse.count("1").await, 1);
    processes.assert_ran_where(|invocation| invocation.program() == "pg_restore");
    let setting = BackupSetting::current().await?;
    assert_eq!(setting.last_restore_backup.as_deref(), Some(id.as_str()));
    assert_eq!(setting.last_restore_failure, None);

    std::fs::remove_dir_all(directory()).ok();

    Ok(())
}

#[laravel::test(app = app_with_backup_directory)]
async fn a_backup_from_another_schema_cannot_be_restored(app: Application) -> laravel::Result<()> {
    Installation::factory().create().await?;
    let clickhouse = TestClickhouse::start(&app).await;
    let _processes = fake_postgres();
    let admin = User::factory().admin().create().await?;
    let id = backups::create(
        &clickhouse.service,
        laravel::config().section::<Pulsamet>(),
        backups::Trigger::Manual,
    )
    .await?;

    let manifest = directory().join(&id).join("manifest.json");
    let mut content: serde_json::Value = serde_json::from_slice(&std::fs::read(&manifest)?)?;
    content["postgresMigrations"]
        .as_array_mut()
        .expect("migrations")
        .push("2099_01_01_000000_from_the_future".into());
    std::fs::write(&manifest, serde_json::to_vec(&content)?)?;

    app.get("/backups")
        .acting_as(&admin)
        .await
        .assert_inertia()
        .equals("backups.0.restorable", false);
    app.post(format!("/backups/{id}/restoration"))
        .acting_as(&admin)
        .from("/backups")
        .form([("confirmation", id.as_str())])
        .await
        .assert_invalid_messages(&[("confirmation", "PostgreSQL")]);
    assert_eq!(BackupSetting::current().await?.last_restore_at, None);

    std::fs::remove_dir_all(directory()).ok();

    Ok(())
}

#[laravel::test(app = app_with_backup_directory)]
async fn a_failed_backup_leaves_no_partial_copy_and_is_reported(app: Application) -> laravel::Result<()> {
    Installation::factory().create().await?;
    let _clickhouse = TestClickhouse::start(&app).await;
    let _processes = process::fake()
        .with(
            "pg_dump *",
            process::result().error_output("connection refused\n").exit_code(1),
        )
        .prevent_stray_processes();
    let admin = User::factory().admin().create().await?;

    app.post("/backups")
        .acting_as(&admin)
        .from("/backups")
        .await
        .assert_redirect_back();

    let setting = BackupSetting::current().await?;
    assert!(
        setting
            .last_failure
            .as_deref()
            .is_some_and(|failure| failure.contains("connection refused"))
    );
    assert_eq!(std::fs::read_dir(directory())?.count(), 0);

    std::fs::remove_dir_all(directory()).ok();

    Ok(())
}

#[laravel::test(app = app_with_backup_directory)]
async fn saving_the_schedule_waits_for_the_next_slot(app: Application) -> laravel::Result<()> {
    Installation::factory().create().await?;
    let _clickhouse = TestClickhouse::start(&app).await;
    let admin = User::factory().admin().create().await?;
    let queue = queue::fake();
    let settings = &laravel::config().section::<Pulsamet>().clone();
    app.travel_to("2026-12-02T12:00:00Z".parse::<Timestamp>()?);

    app.put("/backups/schedule")
        .acting_as(&admin)
        .from("/backups")
        .form([
            ("frequency", "weekly"),
            ("time", "25:00"),
            ("weekday", "8"),
            ("timezone", "Mars/Olympus"),
            ("keep", "0"),
        ])
        .await
        .assert_invalid(&["time", "weekday", "timezone", "keep"]);
    app.put("/backups/schedule")
        .acting_as(&admin)
        .from("/backups")
        .form([
            ("frequency", "weekly"),
            ("time", "03:00"),
            ("weekday", "1"),
            ("timezone", "Europe/Paris"),
            ("keep", "4"),
        ])
        .await
        .assert_redirect_back_without_errors();

    app.get("/backups")
        .acting_as(&admin)
        .await
        .assert_inertia()
        .equals("schedule.frequency", "weekly")
        .equals(
            "nextRunAt",
            "2026-12-07T02:00:00Z".parse::<Timestamp>()?.as_millisecond(),
        );

    backups::run_schedule(settings).await?;
    queue.assert_nothing_pushed();

    app.travel_to("2026-12-07T02:00:30Z".parse::<Timestamp>()?);
    backups::run_schedule(settings).await?;
    backups::unlock(settings).await;
    backups::run_schedule(settings).await?;
    queue.assert_pushed_times::<CreateBackup>(1);

    std::fs::remove_dir_all(directory()).ok();

    Ok(())
}

#[laravel::test(app = app_with_backup_directory)]
async fn scheduled_backups_keep_only_the_newest_copies(app: Application) -> laravel::Result<()> {
    Installation::factory().create().await?;
    let clickhouse = TestClickhouse::start(&app).await;
    let _processes = fake_postgres();
    let settings = &laravel::config().section::<Pulsamet>().clone();
    let manual = backups::create(&clickhouse.service, settings, backups::Trigger::Manual).await?;
    for day in 1..=3 {
        app.travel_to(format!("2026-12-0{day}T03:00:00Z").parse::<Timestamp>()?);
        backups::create(&clickhouse.service, settings, backups::Trigger::Scheduled).await?;
    }
    backups::prune(settings, 2).await?;

    let mut remaining: Vec<String> = std::fs::read_dir(directory())?
        .map(|entry| entry.map(|entry| entry.file_name().to_string_lossy().into_owned()))
        .collect::<Result<_, _>>()?;
    let mut expected = vec![manual, "20261202-030000".to_owned(), "20261203-030000".to_owned()];
    remaining.sort();
    expected.sort();
    assert_eq!(remaining, expected);

    std::fs::remove_dir_all(directory()).ok();

    Ok(())
}
