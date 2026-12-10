use laravel::auth::Authenticated;
use laravel::prelude::*;

use crate::cloudflare;
use crate::models::{Site, SitePolicy, User};

pub async fn store(Authenticated(user): Authenticated<User>, site: Site) -> laravel::Result<Redirect> {
    user.authorize(SitePolicy::update, &site).await?;

    let status = if cloudflare::request_sync(site.id).await? {
        "Synchronisation demandée : les données arrivent dans la minute."
    } else {
        "Rien à synchroniser : connectez ou reconnectez Cloudflare d'abord."
    };

    Ok(Redirect::back().with("status", status))
}
