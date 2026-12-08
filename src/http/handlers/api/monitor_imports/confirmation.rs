use laravel::auth::Authenticated;
use laravel::config::Section;
use laravel::container::Inject;
use laravel::prelude::*;
use serde_json::{Value, json};

use crate::config::monitoring::Monitoring;
use crate::http::handlers::monitor_imports::confirmation::ConfirmationInput;
use crate::models::{ImportBatch, User};
use crate::monitoring::imports::{self, Selection};
use crate::services::clickhouse::Clickhouse;

pub async fn store(
    Authenticated(_user): Authenticated<User>,
    mut batch: ImportBatch,
    settings: Section<Monitoring>,
    clickhouse: Inject<Clickhouse>,
    Valid(input): Valid<ConfirmationInput>,
) -> laravel::Result<(StatusCode, Json<Value>)> {
    let selection = Selection {
        monitors: input.monitors,
        channels: input.channels,
        maintenances: input.maintenances,
        status_pages: input.status_pages,
        history: input.history,
    };

    let Some(_) = imports::confirm(&mut batch, selection, &settings, &clickhouse).await? else {
        return Ok((
            StatusCode::CONFLICT,
            Json(json!({ "message": "Cet import ne peut plus être confirmé : relancez l'analyse du fichier." })),
        ));
    };

    Ok((StatusCode::OK, Json(json!({ "data": super::detail(&batch).await? }))))
}
