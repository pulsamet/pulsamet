use laravel::auth::policy;
use laravel::model::{create, model};
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

use crate::models::User;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum BackupFrequency {
    Off,
    Daily,
    Weekly,
}

/// Réglages des sauvegardes automatiques et état des dernières opérations : une seule ligne.
#[model]
pub struct BackupSetting {
    pub id: i64,
    pub frequency: BackupFrequency,
    pub time: String,
    /// 1 = lundi … 7 = dimanche.
    pub weekday: i16,
    pub timezone: String,
    pub keep: i32,
    pub last_scheduled_at: Option<Timestamp>,
    pub last_failure_at: Option<Timestamp>,
    pub last_failure: Option<String>,
    pub last_restore_backup: Option<String>,
    pub last_restore_at: Option<Timestamp>,
    pub last_restore_failure: Option<String>,
}

impl BackupSetting {
    pub async fn current() -> laravel::Result<Self> {
        if let Some(setting) = Self::query().order_by(Self::id).first().await? {
            return Ok(setting);
        }

        create!(BackupSetting {
            frequency: BackupFrequency::Off,
            time: "03:00",
            weekday: 1_i16,
            timezone: "UTC",
            keep: 7,
        })
        .await
    }
}

/// Les sauvegardes contiennent toutes les données de l'instance : réservées aux administrateurs.
pub struct BackupPolicy;

#[policy]
impl BackupPolicy {
    pub fn manage(user: &User) -> bool {
        user.is_admin
    }
}
