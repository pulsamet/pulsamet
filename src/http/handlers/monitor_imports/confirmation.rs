use laravel::auth::Authenticated;
use laravel::config::Section;
use laravel::container::Inject;
use laravel::prelude::*;

use crate::config::monitoring::Monitoring;
use crate::models::{ImportBatch, MonitoringPolicy, User};
use crate::monitoring::imports::{self, Selection};
use crate::services::clickhouse::Clickhouse;

#[laravel::input]
#[validate(authorize(MonitoringPolicy::manage))]
pub struct ConfirmationInput {
    #[serde(default)]
    pub monitors: Vec<i64>,
    #[serde(default)]
    pub channels: Vec<i64>,
    #[serde(default)]
    pub maintenances: Vec<i64>,
    #[serde(default)]
    pub status_pages: Vec<i64>,
    #[serde(default)]
    pub history: bool,
}

pub async fn store(
    Authenticated(_user): Authenticated<User>,
    mut batch: ImportBatch,
    settings: Section<Monitoring>,
    clickhouse: Inject<Clickhouse>,
    Valid(input): Valid<ConfirmationInput>,
) -> laravel::Result<Redirect> {
    let selection = Selection {
        monitors: input.monitors,
        channels: input.channels,
        maintenances: input.maintenances,
        status_pages: input.status_pages,
        history: input.history,
    };

    let message = match imports::confirm(&mut batch, selection, &settings, &clickhouse).await? {
        Some(summary) => format!(
            "Import terminé : {} créé(s), {} ignoré(s), {} refusé(s). Les moniteurs importés sont en pause, vérifiez-les avant de les reprendre.",
            summary.created, summary.skipped, summary.failed
        ),
        None => "Cet import ne peut plus être confirmé : relancez l'analyse du fichier.".to_owned(),
    };

    Ok(Redirect::back().with("status", message))
}
