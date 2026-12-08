use laravel::auth::Authenticated;
use laravel::config::Section;
use laravel::prelude::*;
use laravel::rate_limit::{self, Limit};
use serde_json::{Value, json};

use crate::config::monitoring::Monitoring;
use crate::models::{MonitoringPolicy, NotificationChannel, User};
use crate::monitoring::notifications;

pub async fn store(
    Authenticated(user): Authenticated<User>,
    channel: NotificationChannel,
    settings: Section<Monitoring>,
) -> laravel::Result<Json<Value>> {
    user.authorize(MonitoringPolicy::manage, ()).await?;
    rate_limit::attempt(&format!("channel-test:{}", channel.id), Limit::per_minute(5)).await??;

    let outcome = notifications::test(&channel, &settings).await;

    Ok(Json(
        json!({ "data": { "sent": outcome.is_ok(), "error": outcome.err() } }),
    ))
}
