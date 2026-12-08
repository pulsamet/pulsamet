use std::fmt;

use pulsamet_monitoring::Target;
use serde::Serialize;
use serde_json::Value;

use crate::report::Report;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SourceFormat {
    Json,
    Sqlite,
}

/// Plafonds appliqués à un fichier non fiable.
#[derive(Debug, Clone)]
pub struct Limits {
    /// Taille maximale du fichier, en octets.
    pub max_bytes: u64,
    /// Nombre maximal de moniteurs (groupes compris) : au-delà, l'analyse échoue.
    pub max_monitors: usize,
    /// Nombre maximal de battements conservés (les plus récents) : au-delà, l'historique est tronqué.
    pub max_heartbeats: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            max_bytes: 50 * 1024 * 1024,
            max_monitors: 5_000,
            max_heartbeats: 500_000,
        }
    }
}

/// Résultat de l'analyse d'une sauvegarde Uptime Kuma, prêt à être prévisualisé puis importé.
///
/// Contient des secrets (mots de passe, jetons, URL de webhook) : pour journaliser ou afficher
/// un résumé, passer par [`KumaBackup::report`].
#[derive(Debug, Clone, Serialize)]
pub struct KumaBackup {
    pub format: SourceFormat,
    pub version: Option<String>,
    pub monitors: Vec<ImportedMonitor>,
    pub groups: Vec<ImportedGroup>,
    pub channels: Vec<ImportedChannel>,
    pub maintenances: Vec<ImportedMaintenance>,
    pub status_pages: Vec<ImportedStatusPage>,
    pub heartbeats: Vec<ImportedHeartbeat>,
    pub heartbeats_truncated: bool,
}

impl KumaBackup {
    /// Résumé sans aucune valeur secrète : noms, identifiants source, compatibilité, raisons,
    /// avertissements et noms des secrets à reconfigurer.
    pub fn report(&self) -> Report {
        Report::from(self)
    }
}

#[derive(Clone, PartialEq, Serialize)]
pub struct ImportedMonitor {
    pub source_id: i64,
    pub name: String,
    pub kuma_type: String,
    pub active: bool,
    pub group_source_id: Option<i64>,
    pub interval_seconds: u32,
    pub retry_interval_seconds: u32,
    pub max_retries: u32,
    pub timeout_seconds: u32,
    /// La cible convertie (secrets inclus), ou les raisons de l'incompatibilité.
    pub target: Result<Target, Vec<String>>,
    /// Réglages Kuma ignorés faute de pendant dans Pulsamet.
    pub warnings: Vec<String>,
    /// Noms (jamais les valeurs) des secrets présents dans `target`.
    pub secrets: Vec<String>,
    pub channel_source_ids: Vec<i64>,
}

impl fmt::Debug for ImportedMonitor {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let target = match &self.target {
            Ok(_) => "Ok(<masqué>)".to_owned(),
            Err(reasons) => format!("Err({reasons:?})"),
        };
        f.debug_struct("ImportedMonitor")
            .field("source_id", &self.source_id)
            .field("name", &self.name)
            .field("kuma_type", &self.kuma_type)
            .field("active", &self.active)
            .field("group_source_id", &self.group_source_id)
            .field("target", &format_args!("{target}"))
            .field("warnings", &self.warnings)
            .field("secrets", &self.secrets)
            .field("channel_source_ids", &self.channel_source_ids)
            .finish_non_exhaustive()
    }
}

/// Moniteur Kuma de type `group` : un regroupement, pas une vérification.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ImportedGroup {
    pub source_id: i64,
    pub name: String,
    pub parent_source_id: Option<i64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ChannelKind {
    Email,
    Discord,
    Telegram,
    Slack,
    Webhook,
}

#[derive(Clone, PartialEq, Serialize)]
pub struct ImportedChannel {
    pub source_id: i64,
    pub name: String,
    pub active: bool,
    /// Le type Pulsamet, ou la raison pour laquelle la notification n'est pas importable.
    pub kind: Result<ChannelKind, String>,
    /// Réglages aux clés Pulsamet. Contient des secrets : ne jamais journaliser.
    pub settings: Value,
    /// Noms (jamais les valeurs) des secrets présents dans `settings`.
    pub secrets: Vec<String>,
    pub warnings: Vec<String>,
}

impl fmt::Debug for ImportedChannel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ImportedChannel")
            .field("source_id", &self.source_id)
            .field("name", &self.name)
            .field("active", &self.active)
            .field("kind", &self.kind)
            .field("settings", &"<masqué>")
            .field("secrets", &self.secrets)
            .field("warnings", &self.warnings)
            .finish()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum MaintenanceKind {
    /// Fenêtre unique. Dates en RFC 3339 ou `YYYY-MM-DD HH:MM:SS` (heure locale du fuseau `timezone`).
    Once {
        starts_at: String,
        ends_at: String,
        timezone: String,
    },
    /// Fenêtre hebdomadaire. Jours de 1 (lundi) à 7 (dimanche), heures `HH:MM` locales au fuseau.
    Weekly {
        weekdays: Vec<u8>,
        start_time: String,
        end_time: String,
        timezone: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ImportedMaintenance {
    pub source_id: i64,
    pub title: String,
    pub description: Option<String>,
    pub active: bool,
    /// Stratégie Kuma d'origine (`single`, `cron`, `manual`...).
    pub strategy: String,
    pub kind: Result<MaintenanceKind, String>,
    pub monitor_source_ids: Vec<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ImportedStatusPage {
    pub source_id: i64,
    pub slug: String,
    pub title: String,
    pub description: Option<String>,
    pub published: bool,
    /// Groupes ordonnés : nom et identifiants source des moniteurs.
    pub groups: Vec<(String, Vec<i64>)>,
    pub warnings: Vec<String>,
}

/// Battement d'historique. Le message (`msg`) n'est volontairement pas conservé.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ImportedHeartbeat {
    pub monitor_source_id: i64,
    /// UTC, `YYYY-MM-DD HH:MM:SS` avec millisecondes éventuelles.
    pub time: String,
    /// 0 down, 1 up, 2 pending, 3 maintenance.
    pub status: u8,
    pub ping_ms: Option<u32>,
    pub important: bool,
}
