use laravel::auth::Authenticated;
use laravel::prelude::*;

use crate::models::{Site, SitePolicy, User};

pub const NEW_KEY: &str = "newServerKey";

/// The plain key is flashed once for the settings page: only its hash is stored.
pub async fn store(Authenticated(user): Authenticated<User>, mut site: Site) -> laravel::Result<Redirect> {
    user.authorize(SitePolicy::update, &site).await?;

    let key = site.regenerate_server_key().await?;

    Ok(Redirect::back()
        .with(NEW_KEY, key)
        .with("status", "Une nouvelle clé d'API serveur a été générée."))
}

pub async fn destroy(Authenticated(user): Authenticated<User>, mut site: Site) -> laravel::Result<Redirect> {
    user.authorize(SitePolicy::update, &site).await?;

    site.revoke_server_key().await?;

    Ok(Redirect::back().with("status", "La clé d'API serveur a été révoquée."))
}
