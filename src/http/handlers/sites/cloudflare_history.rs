use laravel::auth::Authenticated;
use laravel::container::Inject;
use laravel::prelude::*;

use crate::cloudflare::connection;
use crate::models::{Site, SitePolicy, User};
use crate::services::clickhouse::Clickhouse;

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    site: Site,
    clickhouse: Inject<Clickhouse>,
) -> laravel::Result<Redirect> {
    user.authorize(SitePolicy::update, &site).await?;

    let mut integration = connection::find(site.id).await?.or_abort(404)?;
    connection::delete_history(&mut integration, &clickhouse).await?;

    Ok(Redirect::back().with("status", "Les données Cloudflare importées ont été supprimées."))
}
