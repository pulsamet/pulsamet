//! Import des sauvegardes Uptime Kuma : analyse, aperçu, sélection, confirmation et retour arrière.
//!
//! Le fichier téléversé reste dans `storage/app/monitor-imports/{lot}` le temps de la confirmation
//! (24 h au plus) : le plan d'import contient des secrets et n'est jamais stocké en base, seul le
//! rapport (sans secret) l'est. Tout ce qui est importé est inactif : moniteurs en pause, canaux
//! désactivés, maintenances inactives, pages de statut non publiées. L'utilisateur active ensuite
//! ce qu'il a vérifié ; les formulaires revalident alors la cible.
//!
//! Un objet est identifié par `kuma` + `{type}:{id source}:{nom}` : rejouer un export ne recrée pas
//! ce qui est déjà importé, tandis qu'un objet renommé ou supprimé côté Pulsamet peut être réimporté.

use std::collections::HashMap;
use std::net::IpAddr;
use std::path::{Path, PathBuf};

use laravel::db::{self, Json};
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use laravel::time::civil::DateTime;
use laravel::time::tz::TimeZone;
use pulsamet_kuma::{
    ChannelKind, ImportError, ImportedChannel, ImportedHeartbeat, ImportedMaintenance, ImportedMonitor,
    ImportedStatusPage, KumaBackup, Limits, MaintenanceKind, SourceFormat, detect_format, parse_json, read_sqlite,
};
use pulsamet_monitoring::store::{self, CheckRow};
use pulsamet_monitoring::{Auth, ContentMode, DnsTarget, HttpTarget, Target, headers};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tokio::io::AsyncReadExt;

use crate::config::monitoring::Monitoring;
use crate::http::handlers::monitor_channels;
use crate::models::{
    ChannelSettings, ChannelType, DnsSettings, HeaderSetting, HttpSettings, ImportBatch, ImportItem, MaintenanceWindow,
    Monitor, MonitorSecrets, MonitorState, MonitorType, NotificationChannel, StatusPage, User,
};
use crate::monitoring::{domains, form, heartbeat, now, to_offset};
use crate::services::clickhouse::Clickhouse;

pub const SOURCE_KIND: &str = "kuma";
const EXPIRES_AFTER_HOURS: i64 = 24;
const HISTORY_CHUNK: usize = 10_000;

pub mod status {
    pub const ANALYSED: &str = "analysed";
    pub const IMPORTING: &str = "importing";
    pub const IMPORTED: &str = "imported";
    pub const FAILED: &str = "failed";
    pub const ROLLED_BACK: &str = "rolled_back";
    pub const EXPIRED: &str = "expired";
}

const CREATED: &str = "created";
const SKIPPED: &str = "skipped";
const ITEM_FAILED: &str = "failed";

/// Ce que l'utilisateur a choisi d'importer, par identifiant source Kuma.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Selection {
    #[serde(default)]
    pub monitors: Vec<i64>,
    #[serde(default)]
    pub channels: Vec<i64>,
    #[serde(default)]
    pub maintenances: Vec<i64>,
    #[serde(default)]
    pub status_pages: Vec<i64>,
    /// Importer l'historique des battements des moniteurs créés par ce lot.
    #[serde(default)]
    pub history: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Summary {
    pub created: usize,
    pub skipped: usize,
    pub failed: usize,
    pub checks: usize,
}

fn directory() -> PathBuf {
    laravel::config().app.storage_path("app/monitor-imports")
}

fn stored_path(batch: Uuid) -> PathBuf {
    directory().join(batch.to_string())
}

async fn remove_file(batch: Uuid) {
    let _ = tokio::fs::remove_file(stored_path(batch)).await;
}

async fn load(path: &Path) -> Result<KumaBackup, ImportError> {
    let limits = Limits::default();
    let size = tokio::fs::metadata(path).await?.len();
    if size > limits.max_bytes {
        return Err(ImportError::TooLarge {
            size,
            max: limits.max_bytes,
        });
    }

    let mut prefix = [0u8; 16];
    let read = tokio::fs::File::open(path).await?.read(&mut prefix).await?;
    match detect_format(&prefix[..read]) {
        Some(SourceFormat::Json) => parse_json(&tokio::fs::read(path).await?),
        Some(SourceFormat::Sqlite) => read_sqlite(path).await,
        None => Err(ImportError::UnknownFormat),
    }
}

/// Copie le fichier téléversé hors de la requête et l'analyse. Une analyse qui échoue est
/// enregistrée avec son message (`status = failed`) pour garder une trace de la tentative.
pub async fn analyse(path: &Path, file_name: &str, user: &User) -> laravel::Result<ImportBatch> {
    let id = laravel::str::uuid();
    tokio::fs::create_dir_all(directory()).await?;
    tokio::fs::copy(path, stored_path(id)).await?;

    let outcome = load(&stored_path(id)).await;
    let file_name: String = Path::new(file_name)
        .file_name()
        .map_or(file_name, |name| name.to_str().unwrap_or(file_name))
        .chars()
        .take(255)
        .collect();

    let batch = match outcome {
        Ok(backup) => {
            let format = match backup.format {
                SourceFormat::Json => "json",
                SourceFormat::Sqlite => "sqlite",
            };
            create!(ImportBatch {
                id: id,
                user_id: Some(user.id),
                file_name: file_name,
                format: format,
                source_version: backup.version.clone(),
                status: status::ANALYSED,
                report: serde_json::to_value(backup.report()).unwrap_or_default(),
                selection: json!({}),
            })
            .await?
        }
        Err(error) => {
            remove_file(id).await;
            create!(ImportBatch {
                id: id,
                user_id: Some(user.id),
                file_name: file_name,
                format: "unknown",
                status: status::FAILED,
                report: json!({}),
                selection: json!({}),
                error: Some(error.to_string()),
            })
            .await?
        }
    };

    Ok(batch)
}

fn key(kind: &str, source_id: i64, label: &str) -> String {
    format!("{kind}:{source_id}:{}", label.chars().take(150).collect::<String>())
}

fn monitor_key(monitor: &ImportedMonitor) -> String {
    key("monitor", monitor.source_id, &monitor.name)
}

fn channel_key(channel: &ImportedChannel) -> String {
    key("channel", channel.source_id, &channel.name)
}

fn maintenance_key(maintenance: &ImportedMaintenance) -> String {
    key("maintenance", maintenance.source_id, &maintenance.title)
}

fn status_page_key(page: &ImportedStatusPage) -> String {
    key("status_page", page.source_id, &page.slug)
}

/// Objets déjà importés (clé source -> identifiant de l'objet). Un objet supprimé depuis son
/// import libère sa clé : son élément passe à `deleted`.
async fn known(keys: &[String]) -> laravel::Result<HashMap<String, String>> {
    let items = ImportItem::query()
        .filter(
            ImportItem::source_kind.eq(SOURCE_KIND)
                & ImportItem::status.eq(CREATED)
                & ImportItem::source_key.is_in(keys.to_vec()),
        )
        .get()
        .await?;

    let mut found = HashMap::new();
    for item in items {
        let (Some(kind), Some(object_id)) = (item.object_type.as_deref(), item.object_id.clone()) else {
            continue;
        };
        if exists(kind, &object_id).await? {
            found.insert(item.source_key, object_id);
        } else {
            let id = item.id;
            db::query!("UPDATE monitor_import_items SET status = 'deleted' WHERE id = {id}")
                .update()
                .await?;
        }
    }

    Ok(found)
}

async fn exists(kind: &str, id: &str) -> laravel::Result<bool> {
    Ok(match kind {
        "monitor" => match id.parse::<Uuid>() {
            Ok(id) => Monitor::find(id).await?.is_some(),
            Err(_) => false,
        },
        "channel" => match id.parse::<i64>() {
            Ok(id) => NotificationChannel::find(id).await?.is_some(),
            Err(_) => false,
        },
        "maintenance" => match id.parse::<i64>() {
            Ok(id) => MaintenanceWindow::find(id).await?.is_some(),
            Err(_) => false,
        },
        "status_page" => match id.parse::<i64>() {
            Ok(id) => StatusPage::find(id).await?.is_some(),
            Err(_) => false,
        },
        _ => false,
    })
}

/// Confirme l'import. Renvoie `None` si le lot n'est plus confirmable (déjà traité, fichier perdu).
/// Tout est écrit dans une transaction ; si l'historique ne passe pas dans ClickHouse, le lot est
/// annulé en entier. Le fichier source est supprimé dans tous les cas.
pub async fn confirm(
    batch: &mut ImportBatch,
    selection: Selection,
    settings: &Monitoring,
    clickhouse: &Clickhouse,
) -> laravel::Result<Option<Summary>> {
    let id = batch.id;
    let at = now();
    let claimed = db::query!(
        "UPDATE monitor_import_batches SET status = 'importing', updated_at = {at} WHERE id = {id} AND status = 'analysed'"
    )
    .update()
    .await?;
    if claimed == 0 {
        return Ok(None);
    }

    let backup = match load(&stored_path(id)).await {
        Ok(backup) => backup,
        Err(error) => {
            fail(batch, &error.to_string()).await?;
            return Ok(None);
        }
    };

    let written = db::transaction(async |_| Import::new(id, &backup, &selection, settings).await?.run().await).await;
    let (mut summary, created) = match written {
        Ok(written) => written,
        Err(error) => {
            fail(batch, "L'import a échoué, rien n'a été créé.").await?;
            return Err(error);
        }
    };

    if selection.history && !created.is_empty() {
        match import_history(clickhouse, &backup, &created).await {
            Ok(count) => summary.checks = count,
            Err(error) => {
                undo(
                    batch,
                    clickhouse,
                    status::FAILED,
                    Some("L'historique n'a pas pu être importé, le lot a été annulé."),
                )
                .await?;
                return Err(error);
            }
        }
    }

    update!(batch {
        status: status::IMPORTED,
        selection: serde_json::to_value(&selection).unwrap_or_default(),
        imported_at: Some(now()),
    })
    .await?;
    remove_file(id).await;

    Ok(Some(summary))
}

async fn fail(batch: &mut ImportBatch, message: &str) -> laravel::Result<()> {
    update!(batch {
        status: status::FAILED,
        error: Some(message.to_owned()),
    })
    .await?;
    remove_file(batch.id).await;

    Ok(())
}

/// Supprime uniquement ce que ce lot a créé, historique ClickHouse compris. Renvoie `false` si le
/// lot n'a pas été importé ou a déjà été annulé.
pub async fn rollback(batch: &mut ImportBatch, clickhouse: &Clickhouse) -> laravel::Result<bool> {
    if batch.status != status::IMPORTED {
        return Ok(false);
    }

    undo(batch, clickhouse, status::ROLLED_BACK, None).await?;

    Ok(true)
}

async fn undo(
    batch: &mut ImportBatch,
    clickhouse: &Clickhouse,
    final_status: &str,
    error: Option<&str>,
) -> laravel::Result<()> {
    let items = ImportItem::query()
        .filter(ImportItem::batch_id.eq(batch.id) & ImportItem::status.eq(CREATED))
        .get()
        .await?;
    let ids = |kind: &str| -> Vec<String> {
        items
            .iter()
            .filter(|item| item.object_type.as_deref() == Some(kind))
            .filter_map(|item| item.object_id.clone())
            .collect()
    };
    let numeric = |kind: &str| -> Vec<i64> { ids(kind).iter().filter_map(|id| id.parse().ok()).collect() };
    let monitors: Vec<Uuid> = ids("monitor").iter().filter_map(|id| id.parse().ok()).collect();

    // ClickHouse d'abord : en cas d'échec rien n'a bougé dans PostgreSQL et l'annulation peut être relancée.
    for monitor in &monitors {
        store::delete_monitor_checks(clickhouse.client(), *monitor).await?;
    }

    let (channels, maintenances, pages) = (numeric("channel"), numeric("maintenance"), numeric("status_page"));
    db::transaction(async |_| {
        Monitor::query()
            .filter(Monitor::id.is_in(monitors.clone()))
            .delete()
            .await?;
        NotificationChannel::query()
            .filter(NotificationChannel::id.is_in(channels.clone()))
            .delete()
            .await?;
        MaintenanceWindow::query()
            .filter(MaintenanceWindow::id.is_in(maintenances.clone()))
            .delete()
            .await?;
        StatusPage::query()
            .filter(StatusPage::id.is_in(pages.clone()))
            .delete()
            .await?;

        let batch_id = batch.id;
        db::query!(
            "UPDATE monitor_import_items SET status = 'rolled_back' WHERE batch_id = {batch_id} AND status = 'created'"
        )
        .update()
        .await?;

        Ok(())
    })
    .await?;

    update!(batch {
        status: final_status,
        error: error.map(str::to_owned),
        rolled_back_at: Some(now()),
    })
    .await?;

    Ok(())
}

/// Passe à `expired` les analyses jamais confirmées après 24 h et supprime leur fichier.
pub async fn purge_expired() -> laravel::Result<usize> {
    let cutoff = now() - EXPIRES_AFTER_HOURS.hours();
    let stale = ImportBatch::query()
        .filter(ImportBatch::status.eq(status::ANALYSED) & ImportBatch::created_at.le(cutoff))
        .get()
        .await?;

    for batch in &stale {
        remove_file(batch.id).await;
        let id = batch.id;
        db::query!("UPDATE monitor_import_batches SET status = 'expired' WHERE id = {id}")
            .update()
            .await?;
    }

    Ok(stale.len())
}

enum Step {
    Create,
    Skip,
    Existing(String),
}

/// Écriture d'un lot. Les identifiants déjà importés servent aussi à relier les objets entre eux.
struct Import<'a> {
    batch: Uuid,
    backup: &'a KumaBackup,
    selection: &'a Selection,
    settings: &'a Monitoring,
    known: HashMap<String, String>,
    summary: Summary,
    channels: HashMap<i64, i64>,
    monitors: HashMap<i64, Uuid>,
    created: Vec<(i64, Uuid, MonitorType)>,
}

type Written = (Summary, Vec<(i64, Uuid, MonitorType)>);

impl<'a> Import<'a> {
    async fn new(
        batch: Uuid,
        backup: &'a KumaBackup,
        selection: &'a Selection,
        settings: &'a Monitoring,
    ) -> laravel::Result<Self> {
        let keys: Vec<String> = backup
            .monitors
            .iter()
            .map(monitor_key)
            .chain(backup.channels.iter().map(channel_key))
            .chain(backup.maintenances.iter().map(maintenance_key))
            .chain(backup.status_pages.iter().map(status_page_key))
            .collect();

        Ok(Self {
            batch,
            backup,
            selection,
            settings,
            known: known(&keys).await?,
            summary: Summary::default(),
            channels: HashMap::new(),
            monitors: HashMap::new(),
            created: Vec::new(),
        })
    }

    async fn run(mut self) -> laravel::Result<Written> {
        self.import_channels().await?;
        self.import_monitors().await?;
        self.import_maintenances().await?;
        self.import_status_pages().await?;

        Ok((self.summary, self.created))
    }

    async fn record(
        &mut self,
        key: &str,
        object: Option<(&str, String)>,
        status: &str,
        message: Option<String>,
    ) -> laravel::Result<()> {
        match status {
            CREATED => self.summary.created += 1,
            SKIPPED => self.summary.skipped += 1,
            _ => self.summary.failed += 1,
        }
        let (object_type, object_id) = object.unzip();
        create!(ImportItem {
            batch_id: self.batch,
            source_kind: SOURCE_KIND,
            source_key: key,
            object_type: object_type,
            object_id: object_id,
            status: status,
            message: message.map(|message| message.chars().take(250).collect::<String>()),
        })
        .await?;

        Ok(())
    }

    async fn failed(&mut self, key: &str, reason: impl Into<String>) -> laravel::Result<()> {
        self.record(key, None, ITEM_FAILED, Some(reason.into())).await
    }

    async fn step(&mut self, key: &str, selected: bool) -> laravel::Result<Step> {
        if let Some(id) = self.known.get(key).cloned() {
            if selected {
                self.record(
                    key,
                    None,
                    SKIPPED,
                    Some("Déjà importé par un lot précédent.".to_owned()),
                )
                .await?;
            }
            return Ok(Step::Existing(id));
        }

        Ok(if selected { Step::Create } else { Step::Skip })
    }

    async fn import_channels(&mut self) -> laravel::Result<()> {
        let backup = self.backup;
        for channel in &backup.channels {
            let key = channel_key(channel);
            match self
                .step(&key, self.selection.channels.contains(&channel.source_id))
                .await?
            {
                Step::Skip => {}
                Step::Existing(id) => {
                    if let Ok(id) = id.parse() {
                        self.channels.insert(channel.source_id, id);
                    }
                }
                Step::Create => match channel_columns(channel) {
                    Err(reason) => self.failed(&key, reason).await?,
                    Ok((kind, config, notes)) => {
                        let created = create!(NotificationChannel {
                            name: &channel.name,
                            kind: kind,
                            hint: monitor_channels::hint(kind, &config),
                            settings: config,
                            enabled: false,
                            is_default: false,
                            weekly_digest: false,
                            import_batch_id: Some(self.batch),
                        })
                        .await?;
                        self.channels.insert(channel.source_id, created.id);
                        let message = join(channel.warnings.iter().cloned().chain(notes));
                        self.record(&key, Some(("channel", created.id.to_string())), CREATED, message)
                            .await?;
                    }
                },
            }
        }

        Ok(())
    }

    async fn import_monitors(&mut self) -> laravel::Result<()> {
        let backup = self.backup;
        for monitor in &backup.monitors {
            let key = monitor_key(monitor);
            match self
                .step(&key, self.selection.monitors.contains(&monitor.source_id))
                .await?
            {
                Step::Skip => {}
                Step::Existing(id) => {
                    if let Ok(id) = id.parse() {
                        self.monitors.insert(monitor.source_id, id);
                    }
                }
                Step::Create => {
                    let target = match &monitor.target {
                        Ok(target) => target,
                        Err(reasons) => {
                            self.failed(&key, reasons.join(" ; ")).await?;
                            continue;
                        }
                    };
                    if let Some(reason) = policy_violation(target, self.settings) {
                        self.failed(&key, reason).await?;
                        continue;
                    }

                    let (created, notes) = create_monitor(self.batch, monitor, target).await?;
                    for source_id in &monitor.channel_source_ids {
                        if let Some(channel_id) = self.channels.get(source_id) {
                            let monitor_id = created.id;
                            db::query!(
                                "INSERT INTO monitor_channels (monitor_id, channel_id) VALUES ({monitor_id}, {channel_id}) ON CONFLICT DO NOTHING"
                            )
                            .insert()
                            .await?;
                        }
                    }
                    self.monitors.insert(monitor.source_id, created.id);
                    self.created.push((monitor.source_id, created.id, created.kind));
                    let message = join(monitor.warnings.iter().cloned().chain(notes));
                    self.record(&key, Some(("monitor", created.id.to_string())), CREATED, message)
                        .await?;
                }
            }
        }

        Ok(())
    }

    async fn import_maintenances(&mut self) -> laravel::Result<()> {
        let backup = self.backup;
        for maintenance in &backup.maintenances {
            let key = maintenance_key(maintenance);
            match self
                .step(&key, self.selection.maintenances.contains(&maintenance.source_id))
                .await?
            {
                Step::Skip | Step::Existing(_) => {}
                Step::Create => {
                    let kind = match &maintenance.kind {
                        Ok(kind) => kind,
                        Err(reason) => {
                            self.failed(&key, reason.clone()).await?;
                            continue;
                        }
                    };
                    let Some(created) = create_maintenance(self.batch, maintenance, kind).await? else {
                        self.failed(&key, "Fuseau horaire ou date illisible.").await?;
                        continue;
                    };
                    let mut linked = 0;
                    for source_id in &maintenance.monitor_source_ids {
                        if let Some(monitor_id) = self.monitors.get(source_id) {
                            let window_id = created.id;
                            db::query!(
                                "INSERT INTO monitor_maintenance_targets (maintenance_window_id, monitor_id) VALUES ({window_id}, {monitor_id}) ON CONFLICT DO NOTHING"
                            )
                            .insert()
                            .await?;
                            linked += 1;
                        }
                    }
                    let note = (linked < maintenance.monitor_source_ids.len())
                        .then(|| "Certains moniteurs liés n'ont pas été importés.".to_owned());
                    self.record(&key, Some(("maintenance", created.id.to_string())), CREATED, note)
                        .await?;
                }
            }
        }

        Ok(())
    }

    async fn import_status_pages(&mut self) -> laravel::Result<()> {
        let backup = self.backup;
        for page in &backup.status_pages {
            let key = status_page_key(page);
            match self
                .step(&key, self.selection.status_pages.contains(&page.source_id))
                .await?
            {
                Step::Skip | Step::Existing(_) => {}
                Step::Create => {
                    if StatusPage::first_where(StatusPage::slug.eq(&page.slug))
                        .await?
                        .is_some()
                    {
                        self.failed(&key, "Une page de statut utilise déjà cette adresse.")
                            .await?;
                        continue;
                    }

                    let created = create!(StatusPage {
                        slug: &page.slug,
                        title: &page.title,
                        description: page.description.clone(),
                        published: false,
                        import_batch_id: Some(self.batch),
                    })
                    .await?;
                    let mut position = 0;
                    for (group, source_ids) in &page.groups {
                        for monitor_id in source_ids.iter().filter_map(|id| self.monitors.get(id)) {
                            let page_id = created.id;
                            db::query!(
                                "INSERT INTO status_page_monitors (status_page_id, monitor_id, group_name, position) VALUES ({page_id}, {monitor_id}, {group}, {position}) ON CONFLICT DO NOTHING"
                            )
                            .insert()
                            .await?;
                            position += 1;
                        }
                    }
                    let message = join(page.warnings.iter().cloned());
                    self.record(&key, Some(("status_page", created.id.to_string())), CREATED, message)
                        .await?;
                }
            }
        }

        Ok(())
    }
}

fn join(messages: impl Iterator<Item = String>) -> Option<String> {
    let joined = messages.collect::<Vec<_>>().join(" ; ");

    (!joined.is_empty()).then_some(joined)
}

fn channel_columns(channel: &ImportedChannel) -> Result<(ChannelType, ChannelSettings, Vec<String>), String> {
    let kind = channel.kind.clone()?;
    let text = |name: &str| channel.settings.get(name).and_then(Value::as_str).map(str::to_owned);
    let mut config = ChannelSettings::default();
    let mut notes = Vec::new();

    let kind = match kind {
        ChannelKind::Email => {
            config.recipients = channel
                .settings
                .get("recipients")
                .and_then(Value::as_array)
                .map(|list| list.iter().filter_map(Value::as_str).map(str::to_lowercase).collect())
                .unwrap_or_default();
            ChannelType::Email
        }
        ChannelKind::Discord => {
            config.webhook_url = text("webhook_url");
            ChannelType::Discord
        }
        ChannelKind::Slack => {
            config.webhook_url = text("webhook_url");
            ChannelType::Slack
        }
        ChannelKind::Telegram => {
            config.bot_token = text("bot_token");
            config.chat_id = text("chat_id");
            ChannelType::Telegram
        }
        ChannelKind::Webhook => {
            config.webhook_url = text("url");
            config.signing_secret = Some(format!("whsec_{}", laravel::str::random(40)));
            notes.push(
                "Secret de signature généré : régénérez-le depuis le canal pour le communiquer au destinataire."
                    .to_owned(),
            );
            ChannelType::Webhook
        }
    };

    Ok((kind, config, notes))
}

/// Les mêmes limites que le formulaire, sauf celles qui ne se vérifient qu'à l'activation.
fn policy_violation(target: &Target, settings: &Monitoring) -> Option<String> {
    let policy = settings.network_policy();
    let private = |host: &str| {
        host.trim_matches(['[', ']'])
            .parse::<IpAddr>()
            .is_ok_and(|ip| !policy.permits(ip))
    };
    const PRIVATE: &str = "Cette adresse n'est pas publique ; l'administrateur doit l'autoriser explicitement.";

    match target {
        Target::Http(http) => {
            if let Err(message) = headers::validate_target(http) {
                return Some(message);
            }
            let url = url::Url::parse(&http.url).ok()?;
            if url.host_str().is_some_and(private) {
                return Some(PRIVATE.to_owned());
            }
            (http.url.starts_with("http://") && !matches!(http.auth, Auth::None))
                .then(|| "Des identifiants ne peuvent pas être envoyés sur HTTP non chiffré.".to_owned())
        }
        Target::Tcp { host, port } => {
            if private(host) {
                Some(PRIVATE.to_owned())
            } else if !policy.permits_port(*port) {
                Some("Ce port n'est pas autorisé par la politique de l'instance.".to_owned())
            } else {
                None
            }
        }
        Target::Icmp { host } => private(host).then(|| PRIVATE.to_owned()),
        Target::Dns(dns) => match dns.resolver {
            Some(_) if !settings.custom_resolvers => {
                Some("Les résolveurs personnalisés sont désactivés sur cette instance.".to_owned())
            }
            Some(resolver) if !policy.permits(resolver.ip()) => {
                Some("Ce résolveur n'est pas une adresse autorisée.".to_owned())
            }
            _ => None,
        },
    }
}

fn nearest_interval(seconds: u32) -> i32 {
    form::INTERVALS
        .iter()
        .copied()
        .min_by_key(|candidate| (i64::from(*candidate) - i64::from(seconds)).abs())
        .unwrap_or(60)
}

/// Crée le moniteur en pause. Renvoie aussi les réglages que Pulsamet a dû ajuster.
async fn create_monitor(
    batch: Uuid,
    imported: &ImportedMonitor,
    target: &Target,
) -> laravel::Result<(Monitor, Vec<String>)> {
    let mut notes = Vec::new();
    let interval = nearest_interval(imported.interval_seconds);
    if u32::try_from(interval).ok() != Some(imported.interval_seconds) {
        notes.push(format!(
            "Intervalle de {} s ramené à {interval} s",
            imported.interval_seconds
        ));
    }
    let timeout = imported.timeout_seconds.clamp(1, 60);
    if timeout != imported.timeout_seconds {
        notes.push(format!("Délai de {} s ramené à {timeout} s", imported.timeout_seconds));
    }
    let retries = i16::try_from(imported.max_retries.min(10)).unwrap_or(10);
    let retry_interval = i32::try_from(imported.retry_interval_seconds.clamp(5, 600)).unwrap_or(15);

    let mut host = None;
    let mut port = None;
    let mut url = None;
    let mut method = None;
    let mut content = None;
    let mut http = None;
    let mut dns = None;
    let mut secrets = MonitorSecrets::default();
    let kind = match target {
        Target::Http(target) => {
            let (settings, plain) = http_settings(target);
            method = Some(target.method.as_str().to_owned());
            url = Some(target.url.clone());
            content = target.content.as_ref().map(|content| {
                let mode = match content.mode {
                    ContentMode::Present => "present",
                    ContentMode::Absent => "absent",
                };
                (mode, content.text.clone())
            });
            secrets = MonitorSecrets {
                auth: target.auth.clone(),
                headers: plain,
            };
            http = Some(settings);
            MonitorType::Http
        }
        Target::Tcp {
            host: name,
            port: number,
        } => {
            host = Some(name.clone());
            port = Some(i32::from(*number));
            MonitorType::Tcp
        }
        Target::Icmp { host: name } => {
            host = Some(name.clone());
            MonitorType::Icmp
        }
        Target::Dns(DnsTarget {
            name,
            record_type,
            expected,
            resolver,
        }) => {
            dns = Some(DnsSettings {
                version: 1,
                name: name.clone(),
                record_type: *record_type,
                expected: expected.clone(),
                resolver: *resolver,
            });
            MonitorType::Dns
        }
    };
    let auth_mode = form::auth_mode(&secrets.auth);
    let (content_mode, content_text) = content.unzip();

    let mut monitor = create!(Monitor {
        name: &imported.name,
        kind: kind,
        target_host: host,
        target_port: port,
        url: url,
        method: method,
        content_match_mode: content_mode.map(str::to_owned),
        content_match_text: content_text,
        http: http,
        dns: dns,
        auth_mode: auth_mode,
        secrets: Some(secrets),
        interval_seconds: interval,
        timeout_ms: timeout as i32 * 1000,
        max_retries: retries,
        retry_interval_seconds: retry_interval,
        enabled: false,
        state: MonitorState::Paused,
        failure_count: 0,
        slow_streak: 0,
        slow_reported: false,
        heartbeat_grace_seconds: heartbeat::DEFAULT_GRACE_SECONDS,
        config_version: 1,
        domain_check_enabled: false,
        behind_cloudflare: false,
        domain_thresholds: Json(Monitor::DEFAULT_THRESHOLDS.to_vec()),
        import_batch_id: Some(batch),
    })
    .await?;
    let domain = domains::registered_domain_of(&monitor);
    update!(monitor {
        registered_domain: domain
    })
    .await?;

    Ok((monitor, notes))
}

/// Réglages HTTP non secrets et valeurs des en-têtes sensibles, rangés comme le fait le formulaire.
fn http_settings(target: &HttpTarget) -> (HttpSettings, std::collections::BTreeMap<String, String>) {
    let mut secret_headers = std::collections::BTreeMap::new();
    let headers = target
        .headers
        .iter()
        .map(|(name, value)| {
            let sensitive = headers::is_sensitive(name);
            if sensitive {
                secret_headers.insert(name.clone(), value.clone());
            }
            HeaderSetting {
                name: name.clone(),
                value: (!sensitive).then(|| value.clone()),
                sensitive,
            }
        })
        .collect();

    (
        HttpSettings {
            version: 1,
            headers,
            body: target.body.clone(),
            expected_status: target.expected_status.clone(),
            assertions: target.assertions.clone(),
            max_redirects: target.max_redirects,
        },
        secret_headers,
    )
}

/// `None` si le fuseau ou une date est illisible.
async fn create_maintenance(
    batch: Uuid,
    imported: &ImportedMaintenance,
    kind: &MaintenanceKind,
) -> laravel::Result<Option<MaintenanceWindow>> {
    let reason = imported.description.clone();
    let title = imported.title.clone();

    let window = match kind {
        MaintenanceKind::Once {
            starts_at,
            ends_at,
            timezone,
        } => {
            let Ok(tz) = TimeZone::get(timezone) else {
                return Ok(None);
            };
            let (Some(starts), Some(ends)) = (local_datetime(starts_at, &tz), local_datetime(ends_at, &tz)) else {
                return Ok(None);
            };
            create!(MaintenanceWindow {
                title: title,
                reason: reason,
                kind: "once",
                timezone: timezone.clone(),
                starts_at: Some(starts),
                ends_at: Some(ends),
                weekdays: Json(Vec::<i8>::new()),
                active: false,
                import_batch_id: Some(batch),
            })
            .await?
        }
        MaintenanceKind::Weekly {
            weekdays,
            start_time,
            end_time,
            timezone,
        } => {
            if TimeZone::get(timezone).is_err() {
                return Ok(None);
            }
            let weekdays: Vec<i8> = weekdays.iter().filter_map(|day| i8::try_from(*day).ok()).collect();
            create!(MaintenanceWindow {
                title: title,
                reason: reason,
                kind: "weekly",
                timezone: timezone.clone(),
                weekdays: Json(weekdays),
                start_time: Some(start_time.clone()),
                end_time: Some(end_time.clone()),
                active: false,
                import_batch_id: Some(batch),
            })
            .await?
        }
    };

    Ok(Some(window))
}

/// Kuma écrit soit une heure locale (`YYYY-MM-DD HH:MM:SS`), soit un instant RFC 3339 ; Pulsamet
/// stocke l'heure locale du fuseau de la fenêtre.
fn local_datetime(value: &str, tz: &TimeZone) -> Option<DateTime> {
    match value.parse::<Timestamp>() {
        Ok(instant) => Some(instant.to_zoned_datetime(tz.clone()).datetime()),
        Err(_) => value.parse::<DateTime>().ok(),
    }
}

/// Insère les battements des moniteurs créés par ce lot. Le `check_id` dérive du moniteur et de
/// l'instant : rejouer l'insertion ne compte pas deux fois le même battement.
async fn import_history(
    clickhouse: &Clickhouse,
    backup: &KumaBackup,
    created: &[(i64, Uuid, MonitorType)],
) -> laravel::Result<usize> {
    let monitors: HashMap<i64, (Uuid, MonitorType)> = created
        .iter()
        .map(|(source, id, kind)| (*source, (*id, *kind)))
        .collect();
    let mut total = 0;
    let mut rows = Vec::with_capacity(HISTORY_CHUNK);

    for heartbeat in &backup.heartbeats {
        let Some((monitor_id, kind)) = monitors.get(&heartbeat.monitor_source_id) else {
            continue;
        };
        let Some(row) = check_row(heartbeat, *monitor_id, *kind) else {
            continue;
        };
        rows.push(row);
        if rows.len() == HISTORY_CHUNK {
            store::insert_checks(clickhouse.client(), &rows).await?;
            total += rows.len();
            rows.clear();
        }
    }
    store::insert_checks(clickhouse.client(), &rows).await?;

    Ok(total + rows.len())
}

fn check_row(heartbeat: &ImportedHeartbeat, monitor_id: Uuid, kind: MonitorType) -> Option<CheckRow> {
    let at = to_offset(
        heartbeat
            .time
            .parse::<DateTime>()
            .ok()?
            .to_zoned_datetime(TimeZone::UTC)
            .ok()?
            .timestamp(),
    );
    let outcome = match heartbeat.status {
        1 => "up",
        0 => "down",
        _ => "unknown",
    };

    Some(CheckRow {
        check_id: check_id(monitor_id, &heartbeat.time),
        monitor_id,
        site_id: 0,
        scheduled_at: at,
        checked_at: at,
        kind: "periodic".to_owned(),
        outcome: outcome.to_owned(),
        monitor_type: kind.as_str().to_owned(),
        config_version: 1,
        status_code: None,
        latency_ms: heartbeat.ping_ms,
        total_duration_ms: heartbeat.ping_ms,
        content_match: None,
        assertion_passed: None,
        error_category: String::new(),
        detail: String::new(),
        dns_records: Vec::new(),
        in_maintenance: heartbeat.status == 3,
        origin: "imported".to_owned(),
        probe_id: "imported".to_owned(),
    })
}

fn check_id(monitor_id: Uuid, time: &str) -> Uuid {
    let digest = Sha256::new()
        .chain_update(monitor_id.as_bytes())
        .chain_update(time.as_bytes())
        .finalize();
    let mut bytes = [0u8; 16];
    bytes.copy_from_slice(&digest[..16]);

    Uuid::from_bytes(bytes)
}

/// Éléments de l'aperçu : le rapport sans secret, enrichi de ce qui est déjà importé.
pub async fn preview(batch: &ImportBatch) -> laravel::Result<Value> {
    let report = &batch.report;
    let section = |name: &str| report.get(name).and_then(Value::as_array).cloned().unwrap_or_default();
    let (monitors, channels, maintenances, pages) = (
        section("monitors"),
        section("channels"),
        section("maintenances"),
        section("status_pages"),
    );
    let label = |entry: &Value, field: &str| entry.get(field).and_then(Value::as_str).unwrap_or_default().to_owned();
    let source_id = |entry: &Value| entry.get("source_id").and_then(Value::as_i64).unwrap_or_default();

    let keys: Vec<String> = monitors
        .iter()
        .map(|entry| key("monitor", source_id(entry), &label(entry, "name")))
        .chain(
            channels
                .iter()
                .map(|entry| key("channel", source_id(entry), &label(entry, "name"))),
        )
        .chain(
            maintenances
                .iter()
                .map(|entry| key("maintenance", source_id(entry), &label(entry, "title"))),
        )
        .chain(
            pages
                .iter()
                .map(|entry| key("status_page", source_id(entry), &label(entry, "slug"))),
        )
        .collect();
    let known = known(&keys).await?;

    let element = |kind: &str, entry: &Value, name_field: &str| {
        let key = key(kind, source_id(entry), &label(entry, name_field));
        json!({
            "sourceId": source_id(entry),
            "name": label(entry, name_field),
            "kumaType": entry.get("kuma_type"),
            "kind": entry.get("kind"),
            "compatible": entry.get("compatible").and_then(Value::as_bool).unwrap_or(true),
            "reasons": entry.get("reasons").cloned().unwrap_or(json!([])),
            "warnings": entry.get("warnings").cloned().unwrap_or(json!([])),
            "secretsToReconfigure": entry.get("secrets_to_reconfigure").cloned().unwrap_or(json!([])),
            "alreadyImported": known.contains_key(&key),
        })
    };

    Ok(json!({
        "monitors": monitors.iter().map(|entry| element("monitor", entry, "name")).collect::<Vec<_>>(),
        "channels": channels.iter().map(|entry| element("channel", entry, "name")).collect::<Vec<_>>(),
        "maintenances": maintenances.iter().map(|entry| element("maintenance", entry, "title")).collect::<Vec<_>>(),
        "statusPages": pages.iter().map(|entry| element("status_page", entry, "slug")).collect::<Vec<_>>(),
        "groups": section("groups"),
        "heartbeats": report.get("heartbeats").cloned().unwrap_or(Value::Null),
    }))
}

/// Résultat objet par objet d'un lot confirmé.
pub async fn results(batch: &ImportBatch) -> laravel::Result<Vec<Value>> {
    let items = ImportItem::query()
        .filter(ImportItem::batch_id.eq(batch.id))
        .order_by(ImportItem::id)
        .get()
        .await?;

    Ok(items
        .iter()
        .map(|item| {
            let mut parts = item.source_key.splitn(3, ':');
            let kind = parts.next().unwrap_or_default();
            let label = parts.nth(1).unwrap_or_default();

            json!({
                "kind": kind,
                "name": label,
                "status": item.status,
                "message": item.message,
            })
        })
        .collect())
}

/// Document téléchargeable : aucune valeur secrète, seulement des noms, des états et des messages.
pub async fn report_document(batch: &ImportBatch) -> laravel::Result<Value> {
    Ok(json!({
        "batch": {
            "id": batch.id,
            "fileName": batch.file_name,
            "format": batch.format,
            "sourceVersion": batch.source_version,
            "status": batch.status,
            "error": batch.error,
            "createdAt": batch.created_at.to_string(),
            "importedAt": batch.imported_at.map(|at| at.to_string()),
            "rolledBackAt": batch.rolled_back_at.map(|at| at.to_string()),
        },
        "selection": batch.selection,
        "source": batch.report,
        "results": results(batch).await?,
    }))
}
