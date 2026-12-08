mod common;

use common::{SCHEMA_1_23, SCHEMA_2_0, TempDb, assert_no_secret_leak, channel, http, monitor, reasons};
use pulsamet_kuma::{
    ChannelKind, ImportError, Limits, MaintenanceKind, SourceFormat, detect_format, read_sqlite,
    read_sqlite_with_limits,
};
use pulsamet_monitoring::{AssertionOperator, DnsTarget, RecordType, Target};
use serde_json::json;

async fn backup_1_23() -> pulsamet_kuma::KumaBackup {
    let db = TempDb::create(SCHEMA_1_23).await;
    read_sqlite(db.path()).await.unwrap()
}

async fn backup_2_0() -> pulsamet_kuma::KumaBackup {
    let db = TempDb::create(SCHEMA_2_0).await;
    read_sqlite(db.path()).await.unwrap()
}

#[tokio::test]
async fn reads_kuma_1_23_monitors() {
    let backup = backup_1_23().await;
    assert_eq!(backup.format, SourceFormat::Sqlite);
    assert_eq!(backup.version.as_deref(), Some("1.23.16"));
    assert_eq!(backup.groups.len(), 1);
    assert_eq!(backup.monitors.len(), 8);

    let api = monitor(&backup, 2);
    let target = http(&backup, 2);
    assert_eq!(target.expected_status, vec![(200, 299), (301, 301)]);
    assert_eq!(
        target.headers,
        vec![("X-Api-Key".to_owned(), "api-key-secret".to_owned())]
    );
    assert_eq!(api.group_source_id, Some(1));
    assert_eq!(api.channel_source_ids, vec![1, 2]);
    assert!(api.warnings.iter().any(|w| w.contains("ignoreTls")));
    assert_eq!(api.timeout_seconds, 24);

    assert_eq!(monitor(&backup, 3).channel_source_ids, vec![1]);
    assert_eq!(http(&backup, 4).assertions[0].path, "$.data.services[0].status");
    assert!(matches!(monitor(&backup, 5).target, Ok(Target::Tcp { port: 5432, .. })));
    assert!(matches!(monitor(&backup, 6).target, Ok(Target::Icmp { .. })));
    assert!(!monitor(&backup, 6).active);
    assert_eq!(reasons(&backup, 8), ["Type « docker » non pris en charge"]);
    assert_eq!(reasons(&backup, 9), ["Type « push » non pris en charge"]);
}

#[tokio::test]
async fn reads_kuma_1_23_channels() {
    let backup = backup_1_23().await;
    assert_eq!(backup.channels.len(), 3);
    assert_eq!(channel(&backup, 1).kind, Ok(ChannelKind::Discord));
    assert_eq!(channel(&backup, 2).kind, Ok(ChannelKind::Email));
    assert_eq!(
        channel(&backup, 2).settings,
        json!({ "recipients": ["ops@example.test"] })
    );
    assert!(channel(&backup, 3).kind.is_err());
}

#[tokio::test]
async fn reads_maintenances_with_timezones() {
    let backup = backup_1_23().await;

    let single = &backup.maintenances[0];
    assert_eq!(single.monitor_source_ids, vec![2, 5]);
    assert_eq!(
        single.kind,
        Ok(MaintenanceKind::Once {
            starts_at: "2026-01-10 22:00:00".into(),
            ends_at: "2026-01-11 02:00:00".into(),
            timezone: "Europe/Paris".into(),
        })
    );

    let weekly = &backup.maintenances[1];
    assert_eq!(weekly.monitor_source_ids, vec![3]);
    assert_eq!(
        weekly.kind,
        Ok(MaintenanceKind::Weekly {
            weekdays: vec![2, 6, 7],
            start_time: "03:00".into(),
            end_time: "04:30".into(),
            timezone: "Europe/Paris".into(),
        })
    );

    let cron = &backup.maintenances[2];
    assert_eq!(cron.strategy, "cron");
    assert_eq!(cron.kind, Err("Stratégie « cron » non prise en charge".into()));
}

#[tokio::test]
async fn reads_status_pages_in_display_order() {
    let backup = backup_1_23().await;
    let page = &backup.status_pages[0];
    assert_eq!(page.slug, "status");
    assert!(page.published);
    assert!(page.warnings.is_empty());
    assert_eq!(
        page.groups,
        vec![
            ("Infrastructure".to_owned(), vec![5]),
            ("Services".to_owned(), vec![2, 3]),
        ]
    );
}

#[tokio::test]
async fn heartbeats_are_chronological_valid_and_without_messages() {
    let backup = backup_1_23().await;
    assert!(!backup.heartbeats_truncated);
    assert_eq!(backup.heartbeats.len(), 6);

    let times: Vec<_> = backup.heartbeats.iter().map(|h| h.time.as_str()).collect();
    assert!(times.windows(2).all(|pair| pair[0] <= pair[1]));
    assert!(backup.heartbeats.iter().all(|h| h.status <= 3));

    let down = backup.heartbeats.iter().find(|h| h.status == 0).unwrap();
    assert_eq!((down.monitor_source_id, down.ping_ms, down.important), (2, None, true));
    let first = &backup.heartbeats[0];
    assert_eq!(
        (first.time.as_str(), first.ping_ms),
        ("2026-01-01 10:00:00.000", Some(120))
    );
}

#[tokio::test]
async fn truncates_history_keeping_most_recent_beats() {
    let db = TempDb::create(SCHEMA_1_23).await;
    let limits = Limits {
        max_heartbeats: 2,
        ..Limits::default()
    };
    let backup = read_sqlite_with_limits(db.path(), &limits).await.unwrap();

    assert!(backup.heartbeats_truncated);
    assert_eq!(backup.heartbeats.len(), 2);
    assert!(backup.heartbeats.iter().all(|h| h.time == "2026-01-01 10:02:00.000"));
    assert!(backup.report().heartbeats.truncated);
}

#[tokio::test]
async fn reads_kuma_2_0_schema_differences() {
    let backup = backup_2_0().await;
    assert_eq!(backup.version, None);

    let latency = &http(&backup, 2).assertions[0];
    assert_eq!(latency.path, "$.data.latency");
    assert_eq!(latency.operator, AssertionOperator::LessOrEqual);
    assert_eq!(latency.value, Some(json!(250)));

    assert_eq!(
        monitor(&backup, 3).target,
        Ok(Target::Dns(DnsTarget {
            name: "example.test".into(),
            record_type: RecordType::Aaaa,
            expected: None,
            resolver: Some("[2001:4860:4860::8888]:5353".parse().unwrap()),
        }))
    );
    assert!(monitor(&backup, 3).warnings.iter().any(|w| w.contains("Conditions")));
    assert!(reasons(&backup, 4)[0].contains("SRV"));
    assert_eq!(reasons(&backup, 5), ["Type « mongodb » non pris en charge"]);
    assert_eq!(backup.channels[0].kind, Ok(ChannelKind::Telegram));
}

#[tokio::test]
async fn kuma_2_0_status_page_warns_about_password() {
    let backup = backup_2_0().await;
    let page = &backup.status_pages[0];
    assert!(!page.published);
    assert!(page.warnings[0].contains("mot de passe"));
    assert_eq!(page.groups, vec![("Metriques".to_owned(), vec![2])]);
}

#[tokio::test]
async fn server_timezone_resolves_same_as_server_only_when_known() {
    let backup = backup_2_0().await;
    assert!(backup.maintenances.is_empty());

    let db = TempDb::create(SCHEMA_1_23).await;
    let mut conn = sqlx_connect_rw(db.path()).await;
    sqlx::query("DELETE FROM setting").execute(&mut conn).await.unwrap();
    drop(conn);
    let backup = read_sqlite(db.path()).await.unwrap();
    assert_eq!(backup.version, None);
    assert_eq!(
        backup.maintenances[1].kind,
        Err("Fuseau « même que le serveur » sans fuseau serveur connu".into())
    );
}

async fn sqlx_connect_rw(path: &std::path::Path) -> sqlx::SqliteConnection {
    use sqlx::Connection;
    let options = sqlx::sqlite::SqliteConnectOptions::new().filename(path);
    sqlx::SqliteConnection::connect_with(&options).await.unwrap()
}

#[tokio::test]
async fn sqlite_report_and_debug_never_contain_secrets() {
    for backup in [backup_1_23().await, backup_2_0().await] {
        assert_no_secret_leak(&backup);
    }
    let backup = backup_1_23().await;
    let report = serde_json::to_string(&backup.report()).unwrap();
    assert!(report.contains("basic_auth_pass"));
}

#[tokio::test]
async fn rejects_files_that_are_not_sqlite() {
    let db = TempDb::with_bytes(b"{\"monitorList\": []}");
    assert!(matches!(
        read_sqlite(db.path()).await.unwrap_err(),
        ImportError::NotSqlite
    ));

    let short = TempDb::with_bytes(b"SQLite");
    assert!(matches!(
        read_sqlite(short.path()).await.unwrap_err(),
        ImportError::NotSqlite
    ));
}

#[tokio::test]
async fn rejects_corrupted_database_without_panicking() {
    let mut bytes = b"SQLite format 3\0".to_vec();
    bytes.extend(std::iter::repeat_n(0xAB, 4096));
    let db = TempDb::with_bytes(&bytes);
    assert!(read_sqlite(db.path()).await.is_err());
}

#[tokio::test]
async fn rejects_missing_file_and_foreign_database() {
    let missing = std::env::temp_dir().join("pulsamet-kuma-inexistant.db");
    assert!(matches!(read_sqlite(&missing).await.unwrap_err(), ImportError::Io(_)));

    let db = TempDb::create("CREATE TABLE autre (id INTEGER);").await;
    assert!(matches!(
        read_sqlite(db.path()).await.unwrap_err(),
        ImportError::MissingTable("monitor")
    ));
}

#[tokio::test]
async fn enforces_limits() {
    let db = TempDb::create(SCHEMA_1_23).await;

    let few = Limits {
        max_monitors: 2,
        ..Limits::default()
    };
    assert!(matches!(
        read_sqlite_with_limits(db.path(), &few).await.unwrap_err(),
        ImportError::TooManyMonitors { count: 9, max: 2 }
    ));

    let small = Limits {
        max_bytes: 1024,
        ..Limits::default()
    };
    assert!(matches!(
        read_sqlite_with_limits(db.path(), &small).await.unwrap_err(),
        ImportError::TooLarge { max: 1024, .. }
    ));
}

#[tokio::test]
async fn never_modifies_the_source_file() {
    let db = TempDb::create(SCHEMA_1_23).await;
    let before = std::fs::read(db.path()).unwrap();
    read_sqlite(db.path()).await.unwrap();
    assert_eq!(std::fs::read(db.path()).unwrap(), before);
}

#[test]
fn detects_formats_from_file_prefix() {
    assert_eq!(detect_format(b"SQLite format 3\0\x10\x00"), Some(SourceFormat::Sqlite));
    assert_eq!(detect_format(b"  \n{\"version\""), Some(SourceFormat::Json));
    assert_eq!(detect_format(b"\xEF\xBB\xBF{"), Some(SourceFormat::Json));
    assert_eq!(detect_format(b"SQLite format 2"), None);
    assert_eq!(detect_format(b"PK\x03\x04"), None);
    assert_eq!(detect_format(b""), None);
}
