use serde::Serialize;

use crate::model::{KumaBackup, SourceFormat};

/// Résumé d'une sauvegarde sans aucune valeur secrète, sûr à journaliser, afficher ou sérialiser.
#[derive(Debug, Clone, Serialize)]
pub struct Report {
    pub format: SourceFormat,
    pub version: Option<String>,
    pub monitors: Vec<MonitorReport>,
    pub groups: Vec<GroupReport>,
    pub channels: Vec<ChannelReport>,
    pub maintenances: Vec<MaintenanceReport>,
    pub status_pages: Vec<StatusPageReport>,
    pub heartbeats: HeartbeatsReport,
}

#[derive(Debug, Clone, Serialize)]
pub struct MonitorReport {
    pub source_id: i64,
    pub name: String,
    pub kuma_type: String,
    pub compatible: bool,
    pub reasons: Vec<String>,
    pub warnings: Vec<String>,
    pub secrets_to_reconfigure: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct GroupReport {
    pub source_id: i64,
    pub name: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct ChannelReport {
    pub source_id: i64,
    pub name: String,
    pub kind: Option<crate::model::ChannelKind>,
    pub compatible: bool,
    pub reasons: Vec<String>,
    pub warnings: Vec<String>,
    pub secrets_to_reconfigure: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct MaintenanceReport {
    pub source_id: i64,
    pub title: String,
    pub strategy: String,
    pub compatible: bool,
    pub reasons: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct StatusPageReport {
    pub source_id: i64,
    pub slug: String,
    pub title: String,
    pub group_count: usize,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct HeartbeatsReport {
    pub count: usize,
    pub truncated: bool,
}

impl From<&KumaBackup> for Report {
    fn from(backup: &KumaBackup) -> Self {
        Self {
            format: backup.format,
            version: backup.version.clone(),
            monitors: backup
                .monitors
                .iter()
                .map(|monitor| MonitorReport {
                    source_id: monitor.source_id,
                    name: monitor.name.clone(),
                    kuma_type: monitor.kuma_type.clone(),
                    compatible: monitor.target.is_ok(),
                    reasons: monitor.target.as_ref().err().cloned().unwrap_or_default(),
                    warnings: monitor.warnings.clone(),
                    secrets_to_reconfigure: monitor.secrets.clone(),
                })
                .collect(),
            groups: backup
                .groups
                .iter()
                .map(|group| GroupReport {
                    source_id: group.source_id,
                    name: group.name.clone(),
                })
                .collect(),
            channels: backup
                .channels
                .iter()
                .map(|channel| ChannelReport {
                    source_id: channel.source_id,
                    name: channel.name.clone(),
                    kind: channel.kind.as_ref().ok().copied(),
                    compatible: channel.kind.is_ok(),
                    reasons: channel.kind.as_ref().err().cloned().into_iter().collect(),
                    warnings: channel.warnings.clone(),
                    secrets_to_reconfigure: channel.secrets.clone(),
                })
                .collect(),
            maintenances: backup
                .maintenances
                .iter()
                .map(|maintenance| MaintenanceReport {
                    source_id: maintenance.source_id,
                    title: maintenance.title.clone(),
                    strategy: maintenance.strategy.clone(),
                    compatible: maintenance.kind.is_ok(),
                    reasons: maintenance.kind.as_ref().err().cloned().into_iter().collect(),
                })
                .collect(),
            status_pages: backup
                .status_pages
                .iter()
                .map(|page| StatusPageReport {
                    source_id: page.source_id,
                    slug: page.slug.clone(),
                    title: page.title.clone(),
                    group_count: page.groups.len(),
                    warnings: page.warnings.clone(),
                })
                .collect(),
            heartbeats: HeartbeatsReport {
                count: backup.heartbeats.len(),
                truncated: backup.heartbeats_truncated,
            },
        }
    }
}
