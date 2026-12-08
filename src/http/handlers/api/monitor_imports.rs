use laravel::auth::Authenticated;
use laravel::http::Created;
use laravel::prelude::*;
use laravel::validation::InvalidInput;
use serde_json::{Value, json};

use crate::http::handlers::monitor_imports::UploadInput;
use crate::models::{ImportBatch, MonitoringPolicy, User};
use crate::monitoring::imports::{self, status};

pub mod confirmation;
pub mod rollback;

/// Analyse une sauvegarde Uptime Kuma sans rien créer ; la confirmation se fait ensuite.
pub async fn store(
    Authenticated(user): Authenticated<User>,
    Valid(input): Valid<UploadInput>,
) -> laravel::Result<Created<Value>> {
    let batch = imports::analyse(input.backup.path(), input.backup.client_name(), &user).await?;
    if batch.status == status::FAILED {
        let mut errors = InvalidInput::new();
        errors.add("backup", batch.error.unwrap_or_default());

        return Err(errors.into());
    }

    Ok(Created(json!({ "data": detail(&batch).await? })))
}

pub async fn show(Authenticated(user): Authenticated<User>, batch: ImportBatch) -> laravel::Result<Json<Value>> {
    user.authorize(MonitoringPolicy::manage, ()).await?;

    Ok(Json(json!({ "data": detail(&batch).await? })))
}

pub async fn detail(batch: &ImportBatch) -> laravel::Result<Value> {
    let preview = if batch.status == status::FAILED || batch.status == status::EXPIRED {
        Value::Null
    } else {
        imports::preview(batch).await?
    };

    Ok(json!({
        "id": batch.id,
        "file_name": batch.file_name,
        "format": batch.format,
        "source_version": batch.source_version,
        "status": batch.status,
        "error": batch.error,
        "preview": preview,
        "results": imports::results(batch).await?,
    }))
}
