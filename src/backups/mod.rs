mod analytics;
mod postgres;
pub mod schedule;

use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use laravel::db;
use laravel::model::update;

use serde::{Deserialize, Serialize};
use tokio::io::AsyncWriteExt;

use crate::config::pulsamet::Pulsamet;
use crate::jobs::{CreateBackup, RestoreBackup};
use crate::models::BackupSetting;
use crate::services::clickhouse::Clickhouse;

const MANIFEST: &str = "manifest.json";
const LOCK: &str = "running.json";
const POSTGRES_DUMP: &str = "postgres.dump";
const CLICKHOUSE_DIRECTORY: &str = "clickhouse";

/// Au-delà, le verrou vient d'un travail interrompu : la restauration a une limite d'une heure.
const STALE_LOCK_MILLISECONDS: i64 = 2 * 60 * 60 * 1000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Trigger {
    Scheduled,
    Manual,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Operation {
    Backup,
    Restore,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Running {
    pub kind: Operation,
    pub backup_id: Option<String>,
    pub started_at: i64,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Backup {
    pub id: String,
    pub created_at: i64,
    pub trigger: Trigger,
    pub size_bytes: u64,
    pub version: String,
    pub restorable: bool,
    pub reason: Option<String>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Manifest {
    id: String,
    created_at: i64,
    trigger: Trigger,
    version: String,
    postgres_migrations: Vec<String>,
    clickhouse_migrations: Vec<String>,
    clickhouse_tables: Vec<String>,
}

struct Schemas {
    postgres: Vec<String>,
    clickhouse: Vec<String>,
}

impl Schemas {
    async fn current(clickhouse: &Clickhouse) -> laravel::Result<Self> {
        Ok(Self {
            postgres: db::query!("SELECT migration FROM migrations ORDER BY migration")
                .select_as::<String>()
                .await?,
            clickhouse: analytics::migrations(clickhouse.client()).await?,
        })
    }

    fn incompatibility(&self, manifest: &Manifest) -> Option<String> {
        let database = if manifest.postgres_migrations != self.postgres {
            "PostgreSQL"
        } else if manifest.clickhouse_migrations != self.clickhouse {
            "ClickHouse"
        } else {
            return None;
        };

        Some(format!(
            "Sauvegarde faite avec la version {} : son schéma {database} ne correspond pas à celui de cette installation.",
            manifest.version
        ))
    }
}

pub fn directory(settings: &Pulsamet) -> PathBuf {
    settings
        .backup_path
        .as_ref()
        .map(PathBuf::from)
        .unwrap_or_else(|| laravel::config().app.storage_path("app/backups"))
}

pub async fn list(clickhouse: &Clickhouse, settings: &Pulsamet) -> laravel::Result<Vec<Backup>> {
    let schemas = Schemas::current(clickhouse).await?;
    let mut backups = Vec::new();
    for (path, manifest) in manifests(&directory(settings)).await? {
        let reason = schemas.incompatibility(&manifest);
        backups.push(Backup {
            size_bytes: size(&path).await?,
            restorable: reason.is_none(),
            reason,
            id: manifest.id,
            created_at: manifest.created_at,
            trigger: manifest.trigger,
            version: manifest.version,
        });
    }

    Ok(backups)
}

pub async fn find(clickhouse: &Clickhouse, settings: &Pulsamet, id: &str) -> laravel::Result<Option<Backup>> {
    Ok(list(clickhouse, settings)
        .await?
        .into_iter()
        .find(|backup| backup.id == id))
}

/// Renvoie `false` si la sauvegarde n'existe pas.
pub async fn delete(settings: &Pulsamet, id: &str) -> laravel::Result<bool> {
    if !is_backup_id(id) {
        return Ok(false);
    }

    match tokio::fs::remove_dir_all(directory(settings).join(id)).await {
        Ok(()) => Ok(true),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error.into()),
    }
}

/// Garde les `keep` sauvegardes planifiées les plus récentes. Les sauvegardes manuelles restent.
pub async fn prune(settings: &Pulsamet, keep: i32) -> laravel::Result<()> {
    let scheduled = manifests(&directory(settings))
        .await?
        .into_iter()
        .filter(|(_, manifest)| manifest.trigger == Trigger::Scheduled);
    for (path, _) in scheduled.skip(usize::try_from(keep).unwrap_or(0)) {
        tokio::fs::remove_dir_all(path).await?;
    }

    Ok(())
}

pub async fn create(clickhouse: &Clickhouse, settings: &Pulsamet, trigger: Trigger) -> laravel::Result<String> {
    let directory = directory(settings);
    let now = laravel::now().timestamp();
    let manifest = Manifest {
        id: now.strftime("%Y%m%d-%H%M%S").to_string(),
        created_at: now.as_millisecond(),
        trigger,
        version: env!("CARGO_PKG_VERSION").to_owned(),
        postgres_migrations: Vec::new(),
        clickhouse_migrations: Vec::new(),
        clickhouse_tables: Vec::new(),
    };
    let partial = directory.join(format!("{}.partial", manifest.id));
    let id = manifest.id.clone();

    if let Err(error) = write(clickhouse, settings, &partial, manifest).await {
        tokio::fs::remove_dir_all(&partial).await.ok();

        return Err(error);
    }
    tokio::fs::rename(&partial, directory.join(&id)).await?;

    Ok(id)
}

async fn write(
    clickhouse: &Clickhouse,
    settings: &Pulsamet,
    path: &Path,
    mut manifest: Manifest,
) -> laravel::Result<()> {
    tokio::fs::create_dir_all(path.join(CLICKHOUSE_DIRECTORY)).await?;
    let schemas = Schemas::current(clickhouse).await?;

    postgres::dump(&settings.database_url, &path.join(POSTGRES_DUMP)).await?;

    let tables = analytics::tables(clickhouse.client()).await?;
    for table in &tables {
        analytics::export(clickhouse.client(), table, &table_file(path, table)).await?;
    }

    manifest.postgres_migrations = schemas.postgres;
    manifest.clickhouse_migrations = schemas.clickhouse;
    manifest.clickhouse_tables = tables;
    tokio::fs::write(path.join(MANIFEST), serde_json::to_vec_pretty(&manifest)?).await?;

    Ok(())
}

/// Remplace les données PostgreSQL et ClickHouse par celles de la sauvegarde. Les tables
/// ClickHouse sont chargées à part puis échangées après la restauration PostgreSQL, qui se fait
/// en une transaction : un échec en cours de route laisse les données en place.
pub async fn restore(clickhouse: &Clickhouse, settings: &Pulsamet, id: &str) -> laravel::Result<()> {
    if !is_backup_id(id) {
        return Err(laravel::Error::msg(format!("Sauvegarde introuvable : {id}")));
    }
    let path = directory(settings).join(id);
    let manifest = read_manifest(&path).await?;
    if let Some(reason) = Schemas::current(clickhouse).await?.incompatibility(&manifest) {
        return Err(laravel::Error::msg(reason));
    }

    let client = clickhouse.client();
    let staged = async {
        for table in &manifest.clickhouse_tables {
            analytics::stage(client, table, &table_file(&path, table)).await?;
        }

        postgres::restore(&settings.database_url, &path.join(POSTGRES_DUMP)).await
    }
    .await;
    if let Err(error) = staged {
        for table in &manifest.clickhouse_tables {
            analytics::discard(client, table).await.ok();
        }

        return Err(error);
    }

    for table in &manifest.clickhouse_tables {
        analytics::swap(client, table).await?;
    }

    Ok(())
}

/// Pose le verrou et met la sauvegarde en file. Renvoie `false` si une opération est en cours.
pub async fn start_backup(settings: &Pulsamet, trigger: Trigger) -> laravel::Result<bool> {
    if !lock(settings, Operation::Backup, None).await? {
        return Ok(false);
    }
    if let Err(error) = (CreateBackup { trigger }).dispatch().await {
        unlock(settings).await;

        return Err(error);
    }

    Ok(true)
}

pub async fn start_restore(settings: &Pulsamet, id: &str) -> laravel::Result<bool> {
    if !lock(settings, Operation::Restore, Some(id)).await? {
        return Ok(false);
    }
    let job = RestoreBackup {
        backup_id: id.to_owned(),
    };
    if let Err(error) = job.dispatch().await {
        unlock(settings).await;

        return Err(error);
    }

    Ok(true)
}

/// Lancée chaque minute par le planificateur.
pub async fn run_schedule(settings: &Pulsamet) -> laravel::Result<()> {
    let mut setting = BackupSetting::current().await?;
    let now = laravel::now().timestamp();
    if !schedule::is_due(&setting, now)? {
        return Ok(());
    }

    update!(setting {
        last_scheduled_at: Some(now)
    })
    .await?;
    if !start_backup(settings, Trigger::Scheduled).await? {
        update!(setting {
            last_failure_at: Some(now),
            last_failure: Some("Sauvegarde planifiée ignorée : une autre opération était en cours.".to_owned())
        })
        .await?;
    }

    Ok(())
}

pub async fn running(settings: &Pulsamet) -> Option<Running> {
    let content = tokio::fs::read(directory(settings).join(LOCK)).await.ok()?;
    let running: Running = serde_json::from_slice(&content).ok()?;
    let age = laravel::now().timestamp().as_millisecond() - running.started_at;

    (age < STALE_LOCK_MILLISECONDS).then_some(running)
}

pub async fn restoring(settings: &Pulsamet) -> bool {
    running(settings)
        .await
        .is_some_and(|running| running.kind == Operation::Restore)
}

pub async fn unlock(settings: &Pulsamet) {
    tokio::fs::remove_file(directory(settings).join(LOCK)).await.ok();
}

async fn lock(settings: &Pulsamet, kind: Operation, backup_id: Option<&str>) -> laravel::Result<bool> {
    let directory = directory(settings);
    tokio::fs::create_dir_all(&directory).await?;
    if running(settings).await.is_none() {
        unlock(settings).await;
    }

    let running = Running {
        kind,
        backup_id: backup_id.map(str::to_owned),
        started_at: laravel::now().timestamp().as_millisecond(),
    };
    let file = tokio::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(directory.join(LOCK))
        .await;
    match file {
        Ok(mut file) => {
            file.write_all(&serde_json::to_vec(&running)?).await?;

            Ok(true)
        }
        Err(error) if error.kind() == ErrorKind::AlreadyExists => Ok(false),
        Err(error) => Err(error.into()),
    }
}

/// Les sauvegardes complètes du dossier, la plus récente d'abord.
async fn manifests(directory: &Path) -> laravel::Result<Vec<(PathBuf, Manifest)>> {
    let mut entries = match tokio::fs::read_dir(directory).await {
        Ok(entries) => entries,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error.into()),
    };

    let mut manifests = Vec::new();
    while let Some(entry) = entries.next_entry().await? {
        if !is_backup_id(&entry.file_name().to_string_lossy()) {
            continue;
        }
        if let Ok(manifest) = read_manifest(&entry.path()).await {
            manifests.push((entry.path(), manifest));
        }
    }
    manifests.sort_by(|(_, first), (_, second)| second.id.cmp(&first.id));

    Ok(manifests)
}

async fn read_manifest(path: &Path) -> laravel::Result<Manifest> {
    let content = tokio::fs::read(path.join(MANIFEST)).await?;

    Ok(serde_json::from_slice(&content)?)
}

async fn size(path: &Path) -> laravel::Result<u64> {
    let mut total = 0;
    let mut pending = vec![path.to_path_buf()];
    while let Some(directory) = pending.pop() {
        let mut entries = tokio::fs::read_dir(&directory).await?;
        while let Some(entry) = entries.next_entry().await? {
            let metadata = entry.metadata().await?;
            if metadata.is_dir() {
                pending.push(entry.path());
            } else {
                total += metadata.len();
            }
        }
    }

    Ok(total)
}

fn table_file(backup: &Path, table: &str) -> PathBuf {
    backup.join(CLICKHOUSE_DIRECTORY).join(format!("{table}.native"))
}

/// `AAAAMMJJ-HHMMSS` : protège aussi les chemins construits à partir de l'URL.
pub fn is_backup_id(id: &str) -> bool {
    id.len() == 15
        && id.char_indices().all(|(index, character)| {
            if index == 8 {
                character == '-'
            } else {
                character.is_ascii_digit()
            }
        })
}
