use laravel::auth::Auth;
use laravel::hash::Password;
use laravel::inertia::{self, Page, props};
use laravel::model::update;
use laravel::prelude::*;
use laravel::time::Timestamp;

use crate::http::handlers::sites;
use crate::models::User;

#[laravel::input]
#[validate(anyone)]
pub struct AcceptInvitation {
    #[validate(required, password(min = 12), confirmed)]
    password: Password,
}

pub async fn show(user: User) -> laravel::Result<Page> {
    ensure_pending(&user)?;

    Ok(inertia::render(
        "Auth/AcceptInvitation",
        props! { name => user.name, email => user.email },
    ))
}

pub async fn update(
    auth: Auth<User>,
    mut user: User,
    Valid(form): Valid<AcceptInvitation>,
) -> laravel::Result<Redirect> {
    ensure_pending(&user)?;

    update!(user {
        password: &form.password,
        invited_at: None::<Timestamp>,
        email_verified_at: laravel::now(),
    })
    .await?;

    auth.login(&user).await?;

    Ok(redirect!(sites::index).with("status", "Bienvenue ! Votre compte est prêt."))
}

fn ensure_pending(user: &User) -> laravel::Result<()> {
    if !user.is_invited() {
        return Err(laravel::abort(404));
    }

    Ok(())
}
