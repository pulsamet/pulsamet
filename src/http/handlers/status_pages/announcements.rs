use laravel::auth::Authenticated;
use laravel::model::{create, update};
use laravel::prelude::*;
use serde::Deserialize;

use crate::models::{MonitoringPolicy, StatusAnnouncement, StatusPage, User};
use crate::monitoring::now;

#[laravel::input]
#[validate(authorize(MonitoringPolicy::manage))]
pub struct AnnouncementInput {
    #[validate(required, max_length(255))]
    title: String,
    #[validate(required, max_length(5000))]
    body: String,
    #[validate(required, one_of(["info", "maintenance", "incident", "resolved"]))]
    kind: String,
}

#[derive(Deserialize)]
pub struct AnnouncementParams {
    announcement: i64,
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    page: StatusPage,
    Valid(input): Valid<AnnouncementInput>,
) -> laravel::Result<Redirect> {
    user.authorize(MonitoringPolicy::manage, ()).await?;

    create!(StatusAnnouncement {
        status_page_id: page.id,
        title: &input.title,
        body: &input.body,
        kind: &input.kind,
        published_at: now(),
    })
    .await?;
    super::forget(&page.slug).await?;

    Ok(Redirect::back().with("status", "L'annonce est publiée."))
}

/// Clôt l'annonce : elle disparaît de la page publique.
pub async fn update(
    Authenticated(user): Authenticated<User>,
    page: StatusPage,
    Params(params): Params<AnnouncementParams>,
) -> laravel::Result<Redirect> {
    user.authorize(MonitoringPolicy::manage, ()).await?;

    let mut announcement = find(&page, params.announcement).await?;
    update!(announcement { ended_at: Some(now()) }).await?;
    super::forget(&page.slug).await?;

    Ok(Redirect::back().with("status", "L'annonce est close."))
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    page: StatusPage,
    Params(params): Params<AnnouncementParams>,
) -> laravel::Result<Redirect> {
    user.authorize(MonitoringPolicy::manage, ()).await?;

    find(&page, params.announcement).await?.delete().await?;
    super::forget(&page.slug).await?;

    Ok(Redirect::back().with("status", "L'annonce a été supprimée."))
}

async fn find(page: &StatusPage, id: i64) -> laravel::Result<StatusAnnouncement> {
    StatusAnnouncement::query()
        .filter(StatusAnnouncement::id.eq(id) & StatusAnnouncement::status_page_id.eq(page.id))
        .first()
        .await?
        .or_abort(404)
}
