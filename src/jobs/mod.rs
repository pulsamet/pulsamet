use laravel::config::Section;
use laravel::container::Inject;
use laravel::model::update;
use laravel::queue::{Queueable, job};
use laravel::time::Timestamp;

use crate::backups::{self, Trigger};
use crate::config::pulsamet::Pulsamet;
use crate::models::BackupSetting;
use crate::monitoring::domains;
use crate::services::clickhouse::Clickhouse;

#[derive(Queueable)]
pub struct CheckNewDomain {
    pub domain: String,
}

#[job]
impl CheckNewDomain {
    pub async fn handle(self) -> laravel::Result<()> {
        domains::check_new(&self.domain).await
    }
}

#[derive(Queueable)]
pub struct DeleteSiteEvents {
    pub site_id: i64,
}

#[job]
impl DeleteSiteEvents {
    pub async fn handle(self, clickhouse: Inject<Clickhouse>) -> laravel::Result<()> {
        pulsamet_analytics::delete_site_events(clickhouse.client(), self.site_id as u64).await?;
        pulsamet_cloudflare::delete_site_metrics(clickhouse.client(), self.site_id as u64).await?;

        Ok(())
    }
}

/// Lancé avec le verrou déjà posé par [`backups::start_backup`], qu'il libère en finissant.
#[derive(Queueable)]
pub struct CreateBackup {
    pub trigger: Trigger,
}

#[job(timeout = 1.hours())]
impl CreateBackup {
    pub async fn handle(self, clickhouse: Inject<Clickhouse>, settings: Section<Pulsamet>) -> laravel::Result<()> {
        let outcome = backups::create(&clickhouse, &settings, self.trigger).await;
        backups::unlock(&settings).await;

        let mut setting = BackupSetting::current().await?;
        match outcome {
            Ok(_) => {
                if self.trigger == Trigger::Scheduled {
                    backups::prune(&settings, setting.keep).await?;
                }
                update!(setting {
                    last_failure_at: None::<Timestamp>,
                    last_failure: None::<String>
                })
                .await?;
            }
            Err(error) => {
                tracing::error!(%error, "backup failed");
                update!(setting {
                    last_failure_at: Some(laravel::now()),
                    last_failure: Some(error.to_string())
                })
                .await?;
            }
        }

        Ok(())
    }
}

#[derive(Queueable)]
pub struct RestoreBackup {
    pub backup_id: String,
}

#[job(timeout = 1.hours())]
impl RestoreBackup {
    pub async fn handle(self, clickhouse: Inject<Clickhouse>, settings: Section<Pulsamet>) -> laravel::Result<()> {
        let outcome = backups::restore(&clickhouse, &settings, &self.backup_id).await;
        backups::unlock(&settings).await;

        if let Err(error) = &outcome {
            tracing::error!(%error, backup = %self.backup_id, "restore failed");
        }
        let mut setting = BackupSetting::current().await?;
        update!(setting {
            last_restore_backup: Some(self.backup_id),
            last_restore_at: Some(laravel::now()),
            last_restore_failure: outcome.err().map(|error| error.to_string())
        })
        .await?;

        Ok(())
    }
}
