use laravel::auth::Authenticated;
use laravel::prelude::*;
use serde_json::{Value, json};

use crate::models::{Monitor, MonitorPolicy, User};
use crate::monitoring::scheduler;

pub async fn store(Authenticated(user): Authenticated<User>, mut monitor: Monitor) -> laravel::Result<Json<Value>> {
    user.authorize(MonitorPolicy::update, &monitor).await?;

    scheduler::pause(&mut monitor, None).await?;

    Ok(Json(json!({ "data": super::detail(&monitor).await? })))
}
