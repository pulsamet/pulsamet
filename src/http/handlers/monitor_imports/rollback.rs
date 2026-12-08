use laravel::auth::Authenticated;
use laravel::container::Inject;
use laravel::prelude::*;

use crate::models::{ImportBatch, MonitoringPolicy, User};
use crate::monitoring::imports;
use crate::services::clickhouse::Clickhouse;

pub async fn store(
    Authenticated(user): Authenticated<User>,
    mut batch: ImportBatch,
    clickhouse: Inject<Clickhouse>,
) -> laravel::Result<Redirect> {
    user.authorize(MonitoringPolicy::manage, ()).await?;

    let message = if imports::rollback(&mut batch, &clickhouse).await? {
        "L'import a été annulé : les objets qu'il avait créés sont supprimés."
    } else {
        "Cet import n'est pas annulable."
    };

    Ok(Redirect::back().with("status", message))
}
