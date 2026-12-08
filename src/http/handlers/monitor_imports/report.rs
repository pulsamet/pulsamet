use laravel::auth::Authenticated;
use laravel::http::Download;
use laravel::prelude::*;

use crate::models::{ImportBatch, MonitoringPolicy, User};
use crate::monitoring::imports;

pub async fn show(Authenticated(user): Authenticated<User>, batch: ImportBatch) -> laravel::Result<Download> {
    user.authorize(MonitoringPolicy::manage, ()).await?;

    let document = serde_json::to_string_pretty(&imports::report_document(&batch).await?)?;

    Ok(Download::new(format!("import-uptime-kuma-{}.json", batch.id), document))
}
