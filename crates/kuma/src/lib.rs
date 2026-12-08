//! Analyseur en lecture seule des sauvegardes Uptime Kuma (1.x JSON, `kuma.db` 1.23 et 2.0).
//!
//! Le crate ne touche ni à la base de Pulsamet ni au fichier source : il produit un plan
//! d'import normalisé ([`KumaBackup`]). L'aperçu, la sélection, l'écriture en base et le
//! retour arrière sont à la charge de l'application. Le plan contient des secrets ; pour tout
//! affichage ou journal, utiliser [`KumaBackup::report`].

mod channel;
mod datetime;
mod error;
mod json;
mod maintenance;
mod model;
mod monitor;
mod raw;
mod report;
mod sqlite;

pub use error::ImportError;
pub use json::{parse_json, parse_json_with_limits};
pub use model::{
    ChannelKind, ImportedChannel, ImportedGroup, ImportedHeartbeat, ImportedMaintenance, ImportedMonitor,
    ImportedStatusPage, KumaBackup, Limits, MaintenanceKind, SourceFormat,
};
pub use report::{
    ChannelReport, GroupReport, HeartbeatsReport, MaintenanceReport, MonitorReport, Report, StatusPageReport,
};
pub use sqlite::{read_sqlite, read_sqlite_with_limits};

pub(crate) const SQLITE_HEADER: &[u8; 16] = b"SQLite format 3\0";

/// Devine le format d'après les premiers octets du fichier (16 octets suffisent).
pub fn detect_format(bytes_prefix: &[u8]) -> Option<SourceFormat> {
    if bytes_prefix.starts_with(SQLITE_HEADER) {
        return Some(SourceFormat::Sqlite);
    }
    let text = bytes_prefix.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes_prefix);
    match text.iter().find(|byte| !byte.is_ascii_whitespace()) {
        Some(b'{') => Some(SourceFormat::Json),
        _ => None,
    }
}
