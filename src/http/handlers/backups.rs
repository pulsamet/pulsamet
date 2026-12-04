use laravel::auth::Authenticated;
use laravel::config::Section;
use laravel::container::Inject;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use serde_json::json;

use crate::backups::{self, Trigger};
use crate::config::pulsamet::Pulsamet;
use crate::models::{BackupPolicy, BackupSetting, User};
use crate::services::clickhouse::Clickhouse;

pub mod restoration;
pub mod schedule;

const BUSY: &str = "Une sauvegarde ou une restauration est déjà en cours.";

pub async fn index(
    Authenticated(user): Authenticated<User>,
    clickhouse: Inject<Clickhouse>,
    settings: Section<Pulsamet>,
) -> laravel::Result<Page> {
    user.authorize(BackupPolicy::manage, ()).await?;

    let setting = BackupSetting::current().await?;
    let next_run_at = backups::schedule::next_slot(&setting, laravel::now().timestamp())?;
    let last_failure = setting
        .last_failure
        .as_ref()
        .zip(setting.last_failure_at)
        .map(|(message, at)| json!({ "at": at.as_millisecond(), "message": message }));
    let last_restore = setting
        .last_restore_backup
        .as_ref()
        .zip(setting.last_restore_at)
        .map(|(backup_id, at)| {
            json!({ "backupId": backup_id, "at": at.as_millisecond(), "failure": setting.last_restore_failure })
        });

    Ok(inertia::render(
        "Backups/Index",
        props! {
            schedule => json!({
                "frequency": setting.frequency,
                "time": setting.time,
                "weekday": setting.weekday,
                "timezone": setting.timezone,
                "keep": setting.keep,
            }),
            nextRunAt => next_run_at.map(|slot| slot.as_millisecond()),
            running => backups::running(&settings).await,
            lastFailure => last_failure,
            lastRestore => last_restore,
            backups => backups::list(&clickhouse, &settings).await?,
        },
    ))
}

pub async fn store(Authenticated(user): Authenticated<User>, settings: Section<Pulsamet>) -> laravel::Result<Redirect> {
    user.authorize(BackupPolicy::manage, ()).await?;

    if !backups::start_backup(&settings, Trigger::Manual).await? {
        return Ok(Redirect::back().with("status", BUSY));
    }

    Ok(Redirect::back().with(
        "status",
        "Sauvegarde lancée. Elle apparaît dans la liste dès qu'elle est terminée.",
    ))
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    settings: Section<Pulsamet>,
    Params(backup): Params<String>,
) -> laravel::Result<Redirect> {
    user.authorize(BackupPolicy::manage, ()).await?;

    if backups::running(&settings).await.is_some() {
        return Ok(Redirect::back().with("status", BUSY));
    }
    if !backups::delete(&settings, &backup).await? {
        return Err(laravel::abort(404));
    }

    Ok(Redirect::back().with("status", format!("La sauvegarde {backup} a été supprimée.")))
}
