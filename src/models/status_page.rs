use laravel::model::{HasMany, model};
use laravel::str::Uuid;
use laravel::time::Timestamp;

#[model(route_key = "slug")]
pub struct StatusPage {
    pub id: i64,
    pub slug: String,
    pub title: String,
    pub description: Option<String>,
    pub logo_url: Option<String>,
    pub published: bool,
    pub import_batch_id: Option<Uuid>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[has_many]
    pub announcements: HasMany<StatusAnnouncement>,
}

#[model]
pub struct StatusAnnouncement {
    pub id: i64,
    pub status_page_id: i64,
    pub title: String,
    pub body: String,
    pub kind: String,
    pub published_at: Timestamp,
    pub ended_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
