use laravel::config::Section;
use laravel::container::Inject;
use laravel::prelude::*;
use laravel::validation::invalid;

use crate::backups;
use crate::config::pulsamet::Pulsamet;
use crate::models::BackupPolicy;
use crate::services::clickhouse::Clickhouse;

#[laravel::input]
#[validate(authorize(BackupPolicy::manage))]
pub struct StoreRestoration {
    #[validate(required)]
    confirmation: String,
}

pub async fn store(
    clickhouse: Inject<Clickhouse>,
    settings: Section<Pulsamet>,
    Params(backup): Params<String>,
    Valid(input): Valid<StoreRestoration>,
) -> laravel::Result<Redirect> {
    let Some(found) = backups::find(&clickhouse, &settings, &backup).await? else {
        return Err(laravel::abort(404));
    };
    if input.confirmation != found.id {
        invalid!(confirmation => "Saisissez l'identifiant de la sauvegarde pour confirmer.");
    }
    if let Some(reason) = found.reason {
        invalid!(confirmation => reason);
    }
    if !backups::start_restore(&settings, &found.id).await? {
        return Ok(Redirect::back().with("status", super::BUSY));
    }

    Ok(Redirect::back().with("status", format!("Restauration de la sauvegarde {} lancée.", found.id)))
}
