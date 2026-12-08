use laravel::auth::Authenticated;
use laravel::prelude::*;
use serde_json::{Value, json};

use crate::http::handlers::monitors::tests;
use crate::models::{Monitor, MonitorPolicy, User};

/// Planifie un test manuel ; son résultat se lit sur `GET /monitors/{id}/checks` sans modifier l'état.
pub async fn store(
    Authenticated(user): Authenticated<User>,
    monitor: Monitor,
) -> laravel::Result<(StatusCode, Json<Value>)> {
    user.authorize(MonitorPolicy::update, &monitor).await?;

    let job = tests::queue(&user, &monitor).await?;

    Ok((StatusCode::ACCEPTED, Json(json!({ "data": tests::result_json(&job) }))))
}
