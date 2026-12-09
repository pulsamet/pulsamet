use laravel::auth::Authenticated;
use laravel::prelude::*;
use serde_json::{Value, json};

use crate::models::{Site, SitePolicy, User};
use crate::monitoring::scheduler;

pub async fn store(Authenticated(user): Authenticated<User>, site: Site) -> laravel::Result<Json<Value>> {
    user.authorize(SitePolicy::update, &site).await?;

    let resumed = scheduler::resume_site(site.id).await?;

    Ok(Json(json!({ "data": { "resumed": resumed } })))
}
