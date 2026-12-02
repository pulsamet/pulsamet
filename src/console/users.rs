use laravel::console::{Console, command};
use laravel::hash::Password;
use laravel::model::{create, update};
use laravel::str;
use laravel::validation::{Validate, ValidationError};

use crate::models::User;

#[derive(Validate)]
struct NewAdmin {
    #[validate(required, max_length(255))]
    name: String,
    #[validate(required, email, max_length(255), unique(User::email))]
    email: String,
    #[validate(password(min = 12))]
    password: Password,
}

/// Create an administrator account. Local recovery procedure when access to the instance is lost.
#[command("user:create-admin")]
pub async fn create_admin(
    /// The administrator's name.
    #[arg(long)]
    name: Option<String>,
    /// The administrator's email address.
    #[arg(long)]
    email: Option<String>,
    console: &mut Console,
) -> laravel::Result<u8> {
    let name = match name {
        Some(name) => name,
        None => console.ask("Nom").required(true).await?,
    };

    let email = match email {
        Some(email) => email,
        None => console.ask("Adresse e-mail").required(true).await?,
    }
    .to_lowercase();

    let password = console
        .password("Mot de passe (12 caractères minimum)")
        .required(true)
        .await?;

    let admin = NewAdmin {
        name,
        email,
        password: Password::from(password),
    };

    match admin.validate().await {
        Ok(()) => {}
        Err(ValidationError::Invalid(errors)) => {
            for (field, messages) in errors.errors() {
                for message in messages {
                    console.error(format!("{field}: {message}"));
                }
            }

            return Ok(1);
        }
        Err(ValidationError::Failed(error)) => return Err(error),
    }

    create!(User {
        name: &admin.name,
        email: &admin.email,
        password: &admin.password,
        is_admin: true,
    })
    .await?;

    console.success(format!("Administrateur {} créé.", admin.email));

    Ok(0)
}

/// Set a new password for a user. Local recovery procedure when no mail server is configured.
#[command("user:reset-password")]
pub async fn reset_password(
    /// The user's email address.
    email: String,
    /// Generate a random password instead of prompting for one.
    #[arg(long)]
    generate: bool,
    console: &mut Console,
) -> laravel::Result<u8> {
    let Some(mut user) = User::first_where(User::email.eq(email.to_lowercase())).await? else {
        console.error(format!("Aucun utilisateur avec l'adresse {email}."));

        return Ok(1);
    };

    let password = if generate {
        str::random(24)
    } else {
        let password = console
            .password("Nouveau mot de passe (12 caractères minimum)")
            .required(true)
            .await?;

        if password.chars().count() < 12 {
            console.error("Le mot de passe doit contenir au moins 12 caractères.");

            return Ok(1);
        }

        password
    };

    update!(user { password: &password }).await?;

    if generate {
        console.line(&password);
    }

    console.success(format!(
        "Mot de passe de {} mis à jour. Les sessions ouvertes sont déconnectées.",
        user.email
    ));

    Ok(0)
}
