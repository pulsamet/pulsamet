use laravel::auth::Authenticated;
use laravel::http::UploadedFile;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::validation::InvalidInput;
use serde_json::{Value, json};

use crate::models::{ImportBatch, MonitoringPolicy, User};
use crate::monitoring::imports::{self, status};

pub mod confirmation;
pub mod report;
pub mod rollback;

const LISTED: u64 = 50;

#[laravel::input]
#[validate(authorize(MonitoringPolicy::manage))]
pub struct UploadInput {
    #[validate(required, max_kilobytes(51200))]
    pub backup: UploadedFile,
}

pub async fn index(Authenticated(user): Authenticated<User>) -> laravel::Result<Page> {
    user.authorize(MonitoringPolicy::manage, ()).await?;

    let batches = ImportBatch::query()
        .latest(ImportBatch::created_at)
        .limit(LISTED)
        .get()
        .await?;
    let user_ids: Vec<i64> = batches.iter().filter_map(|batch| batch.user_id).collect();
    let names: Vec<(i64, String)> = User::query()
        .filter(User::id.is_in(user_ids))
        .get()
        .await?
        .into_iter()
        .map(|user| (user.id, user.name))
        .collect();

    let rows: Vec<Value> = batches
        .iter()
        .map(|batch| {
            let author = batch
                .user_id
                .and_then(|id| names.iter().find(|(user, _)| *user == id))
                .map(|(_, name)| name.clone());
            summary(batch, author)
        })
        .collect();

    Ok(inertia::render("Monitoring/Imports/Index", props! { batches => rows }))
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    Valid(input): Valid<UploadInput>,
) -> laravel::Result<Redirect> {
    let batch = imports::analyse(input.backup.path(), input.backup.client_name(), &user).await?;
    if batch.status == status::FAILED {
        let mut errors = InvalidInput::new();
        errors.add("backup", batch.error.unwrap_or_default());

        return Err(errors.into());
    }

    Ok(redirect!(show, &batch))
}

pub async fn show(Authenticated(user): Authenticated<User>, batch: ImportBatch) -> laravel::Result<Page> {
    user.authorize(MonitoringPolicy::manage, ()).await?;

    let analysed = batch.status == status::ANALYSED;
    let preview = if batch.status == status::FAILED || batch.status == status::EXPIRED {
        Value::Null
    } else {
        imports::preview(&batch).await?
    };

    Ok(inertia::render(
        "Monitoring/Imports/Show",
        props! {
            batch => summary(&batch, None),
            preview,
            results => imports::results(&batch).await?,
            canConfirm => analysed,
            canRollback => batch.status == status::IMPORTED,
        },
    ))
}

fn summary(batch: &ImportBatch, author: Option<String>) -> Value {
    json!({
        "id": batch.id,
        "fileName": batch.file_name,
        "format": batch.format,
        "sourceVersion": batch.source_version,
        "status": batch.status,
        "error": batch.error,
        "author": author,
        "createdAt": batch.created_at.as_millisecond(),
        "importedAt": batch.imported_at.map(|at| at.as_millisecond()),
        "rolledBackAt": batch.rolled_back_at.map(|at| at.as_millisecond()),
    })
}
