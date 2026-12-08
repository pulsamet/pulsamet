#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use pulsamet_kuma::{ImportedChannel, ImportedMonitor, KumaBackup};
use pulsamet_monitoring::{HttpTarget, Target};
use sqlx::sqlite::SqliteConnectOptions;
use sqlx::{Connection, SqliteConnection};

pub const SCHEMA_1_23: &str = include_str!("../fixtures/kuma-1.23-schema.sql");
pub const SCHEMA_2_0: &str = include_str!("../fixtures/kuma-2.0-schema.sql");
pub const EXPORT_1_23: &[u8] = include_bytes!("../fixtures/kuma-1.23-export.json");

/// Valeurs qui ne doivent jamais apparaître dans un rapport ni dans un `Debug`.
pub const SECRETS: &[&str] = &[
    "hunter2-secret",
    "api-key-secret",
    "discord-token-secret",
    "telegram-token-secret",
    "slack-token-secret",
    "webhook-token-secret",
    "smtp-password-secret",
    "pushover-app-secret",
    "push-token-secret",
    "status-page-password-secret",
    "heartbeat-msg-secret",
];

static COUNTER: AtomicUsize = AtomicUsize::new(0);

/// Base SQLite temporaire supprimée à la fin du test.
pub struct TempDb(PathBuf);

impl TempDb {
    pub fn path(&self) -> &Path {
        &self.0
    }

    fn unique_path(extension: &str) -> PathBuf {
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        std::env::temp_dir().join(format!("pulsamet-kuma-{}-{n}.{extension}", std::process::id()))
    }

    pub async fn create(schema: &'static str) -> Self {
        let db = Self(Self::unique_path("db"));
        let options = SqliteConnectOptions::new().filename(&db.0).create_if_missing(true);
        let mut conn = SqliteConnection::connect_with(&options).await.unwrap();
        sqlx::raw_sql(schema).execute(&mut conn).await.unwrap();
        conn.close().await.unwrap();
        db
    }

    pub fn with_bytes(bytes: &[u8]) -> Self {
        let db = Self(Self::unique_path("db"));
        std::fs::write(&db.0, bytes).unwrap();
        db
    }
}

impl Drop for TempDb {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

pub fn monitor(backup: &KumaBackup, source_id: i64) -> &ImportedMonitor {
    backup
        .monitors
        .iter()
        .find(|monitor| monitor.source_id == source_id)
        .unwrap_or_else(|| panic!("moniteur {source_id} introuvable"))
}

pub fn http(backup: &KumaBackup, source_id: i64) -> &HttpTarget {
    match &monitor(backup, source_id).target {
        Ok(Target::Http(http)) => http,
        other => panic!("moniteur {source_id} : cible HTTP attendue, obtenu {other:?}"),
    }
}

pub fn reasons(backup: &KumaBackup, source_id: i64) -> &[String] {
    match &monitor(backup, source_id).target {
        Err(reasons) => reasons,
        Ok(_) => panic!("moniteur {source_id} : incompatibilité attendue"),
    }
}

pub fn channel(backup: &KumaBackup, source_id: i64) -> &ImportedChannel {
    backup
        .channels
        .iter()
        .find(|channel| channel.source_id == source_id)
        .unwrap_or_else(|| panic!("notification {source_id} introuvable"))
}

pub fn assert_no_secret_leak(backup: &KumaBackup) {
    let rendered = [
        serde_json::to_string(&backup.report()).unwrap(),
        format!("{:?}", backup.report()),
        format!("{backup:?}"),
    ];
    for text in &rendered {
        for secret in SECRETS {
            assert!(!text.contains(secret), "le secret « {secret} » fuite");
        }
    }
}
