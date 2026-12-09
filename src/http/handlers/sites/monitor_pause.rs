use laravel::auth::Authenticated;
use laravel::prelude::*;
use laravel::time::ToSpan;

use crate::models::{Site, SitePolicy, User};
use crate::monitoring::{self, scheduler};

#[laravel::input]
#[validate(authorize(SitePolicy::update, route("site")))]
pub struct SitePauseInput {
    #[validate(required, min_value(1), max_value(10080))]
    pub minutes: Option<i64>,
}

impl SitePauseInput {
    pub fn until(&self) -> laravel::time::Timestamp {
        monitoring::now() + self.minutes.unwrap_or_default().minutes()
    }
}

pub async fn store(site: Site, Valid(input): Valid<SitePauseInput>) -> laravel::Result<Redirect> {
    let paused = scheduler::pause_site(site.id, input.until()).await?;

    let status = match paused {
        0 => "Aucun moniteur actif à mettre en pause sur ce site.".to_owned(),
        1 => "1 moniteur est en pause et reprendra tout seul.".to_owned(),
        count => format!("{count} moniteurs sont en pause et reprendront tout seuls."),
    };

    Ok(Redirect::back().with("status", status))
}

pub async fn destroy(Authenticated(user): Authenticated<User>, site: Site) -> laravel::Result<Redirect> {
    user.authorize(SitePolicy::update, &site).await?;

    let resumed = scheduler::resume_site(site.id).await?;

    let status = match resumed {
        0 => "Aucun moniteur du site n'était en pause temporaire.".to_owned(),
        1 => "La surveillance a repris pour 1 moniteur.".to_owned(),
        count => format!("La surveillance a repris pour {count} moniteurs."),
    };

    Ok(Redirect::back().with("status", status))
}
