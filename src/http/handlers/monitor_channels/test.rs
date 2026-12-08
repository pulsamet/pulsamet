use laravel::auth::Authenticated;
use laravel::config::Section;
use laravel::prelude::*;
use laravel::rate_limit::{self, Limit};

use crate::config::monitoring::Monitoring;
use crate::models::{MonitoringPolicy, NotificationChannel, User};
use crate::monitoring::notifications;

/// Envoie un message de test, directement et sans passer par l'outbox.
pub async fn store(
    Authenticated(user): Authenticated<User>,
    channel: NotificationChannel,
    settings: Section<Monitoring>,
) -> laravel::Result<Redirect> {
    user.authorize(MonitoringPolicy::manage, ()).await?;
    rate_limit::attempt(&format!("channel-test:{}", channel.id), Limit::per_minute(5)).await??;

    Ok(match notifications::test(&channel, &settings).await {
        Ok(()) => Redirect::back().with("status", "Le message de test a été envoyé."),
        Err(error) => Redirect::back().with("error", format!("Échec de l'envoi : {error}.")),
    })
}
