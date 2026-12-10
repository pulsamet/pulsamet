use laravel::mail::{self, Mailable};
use laravel::prelude::*;
use laravel::url;

use crate::http::handlers::invitations;
use crate::models::User;

#[derive(Mailable)]
#[mail(subject = "{inviter} vous invite sur {app_name}")]
pub struct Invitation {
    pub name: String,
    pub inviter: String,
    pub app_name: String,
    pub url: String,
}

impl Invitation {
    pub const VALIDITY_DAYS: i64 = 7;

    pub async fn send(user: &User, inviter: &User) -> laravel::Result<()> {
        let invitation = Self {
            name: user.name.clone(),
            inviter: inviter.name.clone(),
            app_name: laravel::config().app.name.clone(),
            url: Self::url(user)?,
        };

        mail::to(user).queue(invitation).await?;

        Ok(())
    }

    pub fn url(user: &User) -> laravel::Result<String> {
        url::temporary_signed_route(invitations::show, Self::VALIDITY_DAYS.days(), user)
    }
}

/// Alerte de monitoring : uniquement un diagnostic expurgé, jamais de corps ni d'en-tête de réponse.
#[derive(Mailable)]
#[mail(subject = "{title}", view = "mail.monitor_alert")]
pub struct MonitorAlert {
    pub title: String,
    pub lines: Vec<String>,
    pub url: Option<String>,
}

#[derive(Mailable)]
#[mail(subject = "{title}", view = "mail.monitoring_digest")]
pub struct MonitoringDigest {
    pub title: String,
    pub headline: String,
    pub sections: Vec<DigestSection>,
    pub url: String,
}

#[derive(Clone, Debug, serde::Serialize)]
pub struct DigestSection {
    pub title: String,
    pub lines: Vec<String>,
}
