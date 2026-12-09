use laravel::prelude::*;
use laravel::time::ToSpan;
use serde_json::{Value, json};

use crate::http::handlers::monitors::pause::PauseInput;
use crate::models::Monitor;
use crate::monitoring::{self, scheduler};

pub async fn store(mut monitor: Monitor, Valid(input): Valid<PauseInput>) -> laravel::Result<Json<Value>> {
    let until = input.minutes.map(|minutes| monitoring::now() + minutes.minutes());
    scheduler::pause(&mut monitor, until).await?;

    Ok(Json(json!({ "data": super::detail(&monitor).await? })))
}
