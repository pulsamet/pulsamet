use laravel::auth::Authenticated;
use laravel::prelude::*;

use crate::models::{Monitor, MonitorPolicy, User};
use crate::monitoring::scheduler;

pub async fn store(Authenticated(user): Authenticated<User>, mut monitor: Monitor) -> laravel::Result<Redirect> {
    user.authorize(MonitorPolicy::update, &monitor).await?;

    scheduler::pause(&mut monitor).await?;

    Ok(Redirect::back().with("status", "Le moniteur est en pause ; aucune alerte ne sera envoyée."))
}

pub async fn destroy(Authenticated(user): Authenticated<User>, mut monitor: Monitor) -> laravel::Result<Redirect> {
    user.authorize(MonitorPolicy::update, &monitor).await?;

    scheduler::resume(&mut monitor).await?;

    Ok(Redirect::back().with("status", "La surveillance a repris."))
}
