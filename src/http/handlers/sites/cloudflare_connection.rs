use laravel::auth::Authenticated;
use laravel::prelude::*;
use laravel::validation::InvalidInput;

use crate::cloudflare::connection::{self, Candidate};
use crate::models::{Site, SitePolicy, User};

#[laravel::input]
#[validate(authorize(SitePolicy::update, route("site")))]
pub struct ConnectionInput {
    #[validate(required, max_length(255))]
    pub token: String,
    #[validate(max_length(64))]
    pub zone_id: Option<String>,
    #[validate(max_length(2000))]
    pub excluded_hosts: Option<String>,
}

impl ConnectionInput {
    pub fn zone_id(&self) -> Option<&str> {
        self.zone_id.as_deref().map(str::trim).filter(|id| !id.is_empty())
    }

    pub fn excluded_hosts(&self) -> Vec<String> {
        self.excluded_hosts
            .as_deref()
            .unwrap_or_default()
            .lines()
            .map(|line| line.trim().to_lowercase())
            .filter(|line| !line.is_empty())
            .take(20)
            .collect()
    }
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    site: Site,
    Valid(input): Valid<ConnectionInput>,
) -> laravel::Result<Redirect> {
    if connection::find(site.id)
        .await?
        .is_some_and(|integration| integration.credentials.is_some())
    {
        let mut errors = InvalidInput::new();
        errors.add(
            "token",
            "Ce site est déjà connecté à Cloudflare. Utilisez « Remplacer le token ».",
        );

        return Err(errors.into());
    }

    let excluded = input.excluded_hosts();
    let candidate = Candidate {
        token: input.token.trim(),
        zone_id: input.zone_id(),
        excluded_hosts: &excluded,
    };
    connection::connect(&site, &user, &candidate)
        .await
        .map_err(connection::CheckError::into_error)?;

    Ok(Redirect::back().with("status", "Cloudflare est connecté : le premier import démarre."))
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    site: Site,
    Valid(input): Valid<ConnectionInput>,
) -> laravel::Result<Redirect> {
    let integration = connection::find(site.id).await?.or_abort(404)?;

    let excluded = input.excluded_hosts();
    let candidate = Candidate {
        token: input.token.trim(),
        zone_id: input.zone_id().or(Some(integration.config.zone_id.as_str())),
        excluded_hosts: &excluded,
    };
    connection::connect(&site, &user, &candidate)
        .await
        .map_err(connection::CheckError::into_error)?;

    Ok(Redirect::back().with(
        "status",
        "Le token Cloudflare a été remplacé. Pensez à révoquer l'ancien dans votre tableau de bord Cloudflare.",
    ))
}

pub async fn destroy(Authenticated(user): Authenticated<User>, site: Site) -> laravel::Result<Redirect> {
    user.authorize(SitePolicy::update, &site).await?;

    let mut integration = connection::find(site.id).await?.or_abort(404)?;
    connection::disconnect(&mut integration).await?;

    Ok(Redirect::back().with(
        "status",
        "Cloudflare est déconnecté. Les données importées sont conservées ; révoquez le token dans votre tableau de bord Cloudflare.",
    ))
}
