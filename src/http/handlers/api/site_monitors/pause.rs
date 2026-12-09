use laravel::prelude::*;
use serde_json::{Value, json};

use crate::http::handlers::sites::monitor_pause::SitePauseInput;
use crate::models::Site;
use crate::monitoring::scheduler;

pub async fn store(site: Site, Valid(input): Valid<SitePauseInput>) -> laravel::Result<Json<Value>> {
    let paused = scheduler::pause_site(site.id, input.until()).await?;

    Ok(Json(json!({ "data": { "paused": paused } })))
}
