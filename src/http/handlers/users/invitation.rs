use laravel::auth::Authenticated;
use laravel::model::update;
use laravel::prelude::*;

use crate::mail::Invitation;
use crate::models::{User, UserPolicy};

pub async fn store(Authenticated(admin): Authenticated<User>, mut user: User) -> laravel::Result<Redirect> {
    admin.authorize(UserPolicy::update, &user).await?;

    if !user.is_invited() {
        return Err(laravel::abort(404));
    }

    update!(user {
        invited_at: laravel::now()
    })
    .await?;
    Invitation::send(&user, &admin).await?;

    Ok(Redirect::back().with("status", format!("L'invitation a été renvoyée à {}.", user.email)))
}
