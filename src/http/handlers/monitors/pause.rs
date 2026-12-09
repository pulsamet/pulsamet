use laravel::auth::Authenticated;
use laravel::prelude::*;
use laravel::time::ToSpan;

use crate::models::{Monitor, MonitorPolicy, User};
use crate::monitoring::{self, scheduler};

#[laravel::input]
#[validate(authorize(MonitorPolicy::update, route("monitor")))]
pub struct PauseInput {
    #[validate(min_value(1), max_value(10080))]
    pub minutes: Option<i64>,
}

pub async fn store(mut monitor: Monitor, Valid(input): Valid<PauseInput>) -> laravel::Result<Redirect> {
    let until = input.minutes.map(|minutes| monitoring::now() + minutes.minutes());
    scheduler::pause(&mut monitor, until).await?;

    let status = match until {
        Some(_) => "Le moniteur est en pause et reprendra tout seul ; aucune alerte ne sera envoyée d'ici là.",
        None => "Le moniteur est en pause ; aucune alerte ne sera envoyée.",
    };

    Ok(Redirect::back().with("status", status))
}

pub async fn destroy(Authenticated(user): Authenticated<User>, mut monitor: Monitor) -> laravel::Result<Redirect> {
    user.authorize(MonitorPolicy::update, &monitor).await?;

    scheduler::resume(&mut monitor).await?;

    Ok(Redirect::back().with("status", "La surveillance a repris."))
}
