use laravel::auth::Auth;
use laravel::config::Section;
use laravel::hash::Password;
use laravel::inertia::{self, Page, props};
use laravel::model::create;
use laravel::prelude::*;

use crate::config::pulsamet::Pulsamet;
use crate::http::handlers::sites;
use crate::models::User;

#[laravel::input]
#[validate(anyone)]
pub struct Register {
    #[validate(required, max_length(255))]
    name: String,
    #[transform(lowercase)]
    #[validate(required, email, max_length(255), unique(User::email))]
    email: String,
    #[validate(required, password(min = 12), confirmed)]
    password: Password,
}

pub async fn create(pulsamet: Section<Pulsamet>) -> laravel::Result<Page> {
    ensure_open(&pulsamet)?;

    Ok(inertia::render("Auth/Register", props! {}))
}

pub async fn store(
    pulsamet: Section<Pulsamet>,
    auth: Auth<User>,
    Valid(form): Valid<Register>,
) -> laravel::Result<Redirect> {
    ensure_open(&pulsamet)?;

    let user = create!(User {
        name: &form.name,
        email: &form.email,
        password: &form.password,
    })
    .await?;

    auth.login(&user).await?;

    Ok(redirect!(sites::create))
}

fn ensure_open(pulsamet: &Pulsamet) -> laravel::Result<()> {
    if !pulsamet.registration {
        laravel::abort!(404);
    }

    Ok(())
}
