use laravel::auth::Authenticated;
use laravel::http::{Created, NoContent};
use laravel::prelude::*;
use serde_json::{Value, json};

use crate::http::handlers::status_pages::{self, StatusPageInput, page_json};
use crate::models::{MonitoringPolicy, StatusPage, User};

pub async fn index(Authenticated(user): Authenticated<User>) -> laravel::Result<Json<Value>> {
    user.authorize(MonitoringPolicy::manage, ()).await?;

    let mut data = Vec::new();
    for page in StatusPage::query().order_by(StatusPage::title).get().await? {
        data.push(page_json(&page).await?);
    }

    Ok(Json(json!({ "data": data })))
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    Valid(input): Valid<StatusPageInput>,
) -> laravel::Result<Created<Value>> {
    user.authorize(MonitoringPolicy::manage, ()).await?;

    let page = status_pages::save(&input, None).await?;

    Ok(Created(json!({ "data": page_json(&page).await? })))
}

pub async fn show(Authenticated(user): Authenticated<User>, page: StatusPage) -> laravel::Result<Json<Value>> {
    user.authorize(MonitoringPolicy::manage, ()).await?;

    Ok(Json(json!({ "data": page_json(&page).await? })))
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    page: StatusPage,
    request: Request,
) -> laravel::Result<Json<Value>> {
    user.authorize(MonitoringPolicy::manage, ()).await?;

    let input: StatusPageInput = request.validate().await?;
    let page = status_pages::save(&input, Some(page)).await?;

    Ok(Json(json!({ "data": page_json(&page).await? })))
}

pub async fn destroy(Authenticated(user): Authenticated<User>, page: StatusPage) -> laravel::Result<NoContent> {
    user.authorize(MonitoringPolicy::manage, ()).await?;

    let slug = page.slug.clone();
    page.delete().await?;
    status_pages::forget(&slug).await?;

    Ok(NoContent)
}
