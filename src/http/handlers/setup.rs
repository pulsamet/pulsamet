use laravel::auth::Auth;
use laravel::db;
use laravel::hash::Password;
use laravel::inertia::{self, Page, props};
use laravel::model::create;
use laravel::prelude::*;
use laravel::validation::ValidatesRequest;

use crate::http::handlers::sites;
use crate::models::{Installation, User};

#[laravel::input]
pub struct Setup {
    #[validate(required, max_length(255))]
    name: String,
    #[transform(lowercase)]
    #[validate(required, email, max_length(255), unique(User::email))]
    email: String,
    #[validate(required, password(min = 12), confirmed)]
    password: Password,
}

impl ValidatesRequest for Setup {
    async fn authorize(_request: &Request) -> laravel::Result<bool> {
        ensure_not_initialized().await?;

        Ok(true)
    }
}

pub async fn show() -> laravel::Result<Page> {
    ensure_not_initialized().await?;

    Ok(inertia::render("Setup", props! {}))
}

pub async fn store(auth: Auth<User>, Valid(form): Valid<Setup>) -> laravel::Result<Redirect> {
    let admin = db::transaction(async |_| {
        ensure_not_initialized().await?;

        let admin = create!(User {
            name: &form.name,
            email: &form.email,
            password: &form.password,
            is_admin: true,
        })
        .await?;

        create!(Installation {
            initialized_at: laravel::now(),
        })
        .await?;

        Ok(admin)
    })
    .await?;

    auth.login(&admin).await?;

    Ok(redirect!(sites::create))
}

async fn ensure_not_initialized() -> laravel::Result<()> {
    if Installation::is_initialized().await? {
        laravel::abort!(404);
    }

    Ok(())
}
