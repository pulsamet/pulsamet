use laravel::auth::Authenticated;
use laravel::http::{Created, NoContent};
use laravel::prelude::*;
use serde_json::{Value, json};

use crate::http::handlers::maintenance_windows::{self, MaintenanceInput, window_json};
use crate::models::{MaintenanceWindow, MonitoringPolicy, User};

pub async fn index(Authenticated(user): Authenticated<User>) -> laravel::Result<Json<Value>> {
    user.authorize(MonitoringPolicy::manage, ()).await?;

    let mut data = Vec::new();
    for window in MaintenanceWindow::query()
        .order_by(MaintenanceWindow::title)
        .get()
        .await?
    {
        data.push(window_json(&window).await?);
    }

    Ok(Json(json!({ "data": data })))
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    Valid(input): Valid<MaintenanceInput>,
) -> laravel::Result<Created<Value>> {
    user.authorize(MonitoringPolicy::manage, ()).await?;

    let window = maintenance_windows::save(&input, None).await?;

    Ok(Created(json!({ "data": window_json(&window).await? })))
}

pub async fn show(Authenticated(user): Authenticated<User>, window: MaintenanceWindow) -> laravel::Result<Json<Value>> {
    user.authorize(MonitoringPolicy::manage, ()).await?;

    Ok(Json(json!({ "data": window_json(&window).await? })))
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    window: MaintenanceWindow,
    request: Request,
) -> laravel::Result<Json<Value>> {
    user.authorize(MonitoringPolicy::manage, ()).await?;

    let input: MaintenanceInput = request.validate().await?;
    let window = maintenance_windows::save(&input, Some(window)).await?;

    Ok(Json(json!({ "data": window_json(&window).await? })))
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    window: MaintenanceWindow,
) -> laravel::Result<NoContent> {
    user.authorize(MonitoringPolicy::manage, ()).await?;

    window.delete().await?;

    Ok(NoContent)
}
