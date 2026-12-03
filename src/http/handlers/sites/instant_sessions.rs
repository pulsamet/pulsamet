use laravel::auth::Authenticated;
use laravel::container::Inject;
use laravel::prelude::*;
use pulsamet_analytics::query;

use crate::http::dashboard::{Dashboard, DashboardQuery};
use crate::models::{Site, SitePolicy, User};
use crate::services::clickhouse::Clickhouse;

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    site: Site,
    Query(params): Query<DashboardQuery>,
    clickhouse: Inject<Clickhouse>,
) -> laravel::Result<Redirect> {
    user.authorize(SitePolicy::update, &site).await?;

    let dashboard = Dashboard::new(&site, params)?;
    let deleted = query::delete_instant_visits(clickhouse.client(), &dashboard.scope).await?;

    let status = match deleted {
        0 => "Aucune session de 0 s à supprimer.".to_owned(),
        1 => "1 session de 0 s a été supprimée.".to_owned(),
        count => format!("{count} sessions de 0 s ont été supprimées."),
    };

    Ok(Redirect::back().with("status", status))
}
