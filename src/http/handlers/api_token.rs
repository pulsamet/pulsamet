use laravel::auth::Authenticated;
use laravel::prelude::*;

use crate::models::User;

pub const NEW_TOKEN: &str = "newApiToken";

/// Le jeton en clair n'est affiché qu'une fois : seule son empreinte est enregistrée.
pub async fn store(Authenticated(mut user): Authenticated<User>) -> laravel::Result<Redirect> {
    let token = user.regenerate_api_token().await?;

    Ok(Redirect::back().with(NEW_TOKEN, token).with(
        "status",
        "Un nouveau jeton d'API a été généré ; l'ancien ne fonctionne plus.",
    ))
}

pub async fn destroy(Authenticated(mut user): Authenticated<User>) -> laravel::Result<Redirect> {
    user.revoke_api_token().await?;

    Ok(Redirect::back().with("status", "Le jeton d'API a été révoqué."))
}
