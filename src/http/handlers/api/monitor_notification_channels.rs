use laravel::auth::Authenticated;
use laravel::config::Section;
use laravel::http::{Created, NoContent};
use laravel::prelude::*;
use serde_json::{Value, json};

use crate::config::monitoring::Monitoring;
use crate::http::handlers::monitor_channels::{self, ChannelInput, channel_json};
use crate::models::{MonitoringPolicy, NotificationChannel, User};

pub mod test;

pub async fn index(Authenticated(user): Authenticated<User>) -> laravel::Result<Json<Value>> {
    user.authorize(MonitoringPolicy::manage, ()).await?;

    let channels = NotificationChannel::query()
        .order_by(NotificationChannel::name)
        .get()
        .await?;

    Ok(Json(
        json!({ "data": channels.iter().map(channel_json).collect::<Vec<_>>() }),
    ))
}

/// Le secret de signature d'un webhook n'est renvoyé qu'une fois, à sa génération.
pub async fn store(
    Authenticated(user): Authenticated<User>,
    settings: Section<Monitoring>,
    Valid(input): Valid<ChannelInput>,
) -> laravel::Result<Created<Value>> {
    user.authorize(MonitoringPolicy::manage, ()).await?;

    let (channel, secret) = monitor_channels::save(&input, None, &settings).await?;

    Ok(Created(
        json!({ "data": channel_json(&channel), "signing_secret": secret }),
    ))
}

pub async fn show(
    Authenticated(user): Authenticated<User>,
    channel: NotificationChannel,
) -> laravel::Result<Json<Value>> {
    user.authorize(MonitoringPolicy::manage, ()).await?;

    Ok(Json(json!({ "data": channel_json(&channel) })))
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    channel: NotificationChannel,
    settings: Section<Monitoring>,
    request: Request,
) -> laravel::Result<Json<Value>> {
    user.authorize(MonitoringPolicy::manage, ()).await?;

    let input: ChannelInput = request.validate().await?;
    let (channel, secret) = monitor_channels::save(&input, Some(channel), &settings).await?;

    Ok(Json(
        json!({ "data": channel_json(&channel), "signing_secret": secret }),
    ))
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    channel: NotificationChannel,
) -> laravel::Result<NoContent> {
    user.authorize(MonitoringPolicy::manage, ()).await?;

    channel.delete().await?;

    Ok(NoContent)
}
