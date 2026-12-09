use laravel::auth::Authenticated;
use laravel::cache;
use laravel::db;
use laravel::inertia::{self, Page, props};
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::validation::InvalidInput;
use serde_json::{Value, json};

use crate::models::{Monitor, MonitoringPolicy, Site, StatusAnnouncement, StatusPage, User};

pub mod announcements;

#[laravel::input]
#[validate(authorize(MonitoringPolicy::manage))]
pub struct StatusPageInput {
    #[transform(lowercase)]
    #[validate(required, alpha_dash, ascii, min_length(2), max_length(64))]
    slug: String,
    #[validate(required, max_length(255))]
    title: String,
    #[validate(max_length(2000))]
    description: Option<String>,
    #[validate(url("https"), max_length(2048))]
    logo_url: Option<String>,
    #[serde(default)]
    published: bool,
    #[serde(default)]
    monitors: Vec<PageMonitorInput>,
}

#[laravel::input]
pub struct PageMonitorInput {
    #[validate(required, uuid)]
    monitor_id: String,
    #[validate(max_length(255))]
    group_name: Option<String>,
    #[validate(max_length(255))]
    display_name: Option<String>,
}

#[derive(db::FromRow)]
struct PageMonitorRow {
    monitor_id: Uuid,
    group_name: String,
    display_name: Option<String>,
}

#[laravel::query]
pub struct CreateQuery {
    site: Option<i64>,
}

pub async fn index(Authenticated(user): Authenticated<User>) -> laravel::Result<Page> {
    user.authorize(MonitoringPolicy::manage, ()).await?;

    let pages: Vec<Value> = StatusPage::query()
        .order_by(StatusPage::title)
        .get()
        .await?
        .iter()
        .map(|page| {
            json!({
                "slug": page.slug,
                "title": page.title,
                "published": page.published,
                "url": format!("/status/{}", page.slug),
                "importBatchId": page.import_batch_id,
            })
        })
        .collect();

    Ok(inertia::render(
        "Monitoring/StatusPages/Index",
        props! { pages, uncoveredSites => uncovered_sites(&user).await? },
    ))
}

pub async fn create(
    Authenticated(user): Authenticated<User>,
    Query(query): Query<CreateQuery>,
) -> laravel::Result<Page> {
    user.authorize(MonitoringPolicy::manage, ()).await?;

    let mut page = json!({
        "slug": "",
        "title": "",
        "description": "",
        "logo_url": "",
        "published": false,
        "monitors": [],
    });
    if let Some(site) = manageable_site(&user, query.site).await? {
        let monitors = Monitor::query()
            .filter(Monitor::site_id.eq(site.id))
            .filter(Monitor::enabled.eq(true))
            .order_by(Monitor::name)
            .get()
            .await?;
        page["title"] = json!(site.name);
        page["slug"] = json!(site.name.ascii().slug());
        page["monitors"] = monitors
            .iter()
            .map(|monitor| json!({ "monitor_id": monitor.id, "group_name": "", "display_name": "" }))
            .collect();
    }

    Ok(inertia::render(
        "Monitoring/StatusPages/Form",
        props! { page, monitors => monitor_options().await?, announcements => Vec::<Value>::new() },
    ))
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    Valid(input): Valid<StatusPageInput>,
) -> laravel::Result<Redirect> {
    user.authorize(MonitoringPolicy::manage, ()).await?;

    let page = save(&input, None).await?;

    Ok(redirect!(edit, &page).with("status", "La page de statut a été créée."))
}

pub async fn save(input: &StatusPageInput, page: Option<StatusPage>) -> laravel::Result<StatusPage> {
    ensure_unique_slug(&input.slug, page.as_ref().map(|page| page.id)).await?;
    let previous_slug = page.as_ref().map(|page| page.slug.clone());
    let description = blank_to_none(&input.description);
    let logo_url = blank_to_none(&input.logo_url);

    let page = db::transaction(async |_| {
        let page = match page {
            Some(mut page) => {
                update!(page {
                    slug: &input.slug,
                    title: &input.title,
                    description,
                    logo_url,
                    published: input.published,
                })
                .await?;
                page
            }
            None => {
                create!(StatusPage {
                    slug: &input.slug,
                    title: &input.title,
                    description,
                    logo_url,
                    published: input.published,
                })
                .await?
            }
        };
        sync_monitors(page.id, &input.monitors).await?;

        Ok(page)
    })
    .await?;
    if let Some(slug) = previous_slug {
        forget(&slug).await?;
    }
    forget(&page.slug).await?;

    Ok(page)
}

pub async fn show(Authenticated(user): Authenticated<User>, page: StatusPage) -> laravel::Result<Redirect> {
    user.authorize(MonitoringPolicy::manage, ()).await?;

    Ok(redirect!(edit, &page))
}

pub async fn edit(Authenticated(user): Authenticated<User>, page: StatusPage) -> laravel::Result<Page> {
    user.authorize(MonitoringPolicy::manage, ()).await?;

    let announcements: Vec<Value> = StatusAnnouncement::query()
        .filter(StatusAnnouncement::status_page_id.eq(page.id))
        .order_by(StatusAnnouncement::published_at.desc())
        .get()
        .await?
        .iter()
        .map(announcement_json)
        .collect();

    Ok(inertia::render(
        "Monitoring/StatusPages/Form",
        props! {
            page => page_json(&page).await?,
            monitors => monitor_options().await?,
            announcements,
        },
    ))
}

pub async fn page_json(page: &StatusPage) -> laravel::Result<Value> {
    let page_id = page.id;
    let rows: Vec<PageMonitorRow> = db::query!(
        "SELECT monitor_id, group_name, display_name FROM status_page_monitors
        WHERE status_page_id = {page_id} ORDER BY position"
    )
    .select_as()
    .await?;

    Ok(json!({
        "id": page.id,
        "slug": page.slug,
        "title": page.title,
        "description": page.description,
        "logo_url": page.logo_url,
        "published": page.published,
        "url": format!("/status/{}", page.slug),
        "monitors": rows.iter().map(|row| json!({
            "monitor_id": row.monitor_id,
            "group_name": row.group_name,
            "display_name": row.display_name,
        })).collect::<Vec<_>>(),
    }))
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    page: StatusPage,
    request: Request,
) -> laravel::Result<Redirect> {
    user.authorize(MonitoringPolicy::manage, ()).await?;

    let input: StatusPageInput = request.validate().await?;
    let page = save(&input, Some(page)).await?;

    Ok(redirect!(edit, &page).with("status", "La page de statut a été enregistrée."))
}

pub async fn destroy(Authenticated(user): Authenticated<User>, page: StatusPage) -> laravel::Result<Redirect> {
    user.authorize(MonitoringPolicy::manage, ()).await?;

    let slug = page.slug.clone();
    page.delete().await?;
    forget(&slug).await?;

    Ok(redirect!(index).with("status", "La page de statut a été supprimée."))
}

pub fn cache_key(slug: &str) -> String {
    format!("status-page:{slug}")
}

pub async fn forget(slug: &str) -> laravel::Result<()> {
    cache::forget(&cache_key(slug)).await?;

    Ok(())
}

async fn ensure_unique_slug(slug: &str, except: Option<i64>) -> laravel::Result<()> {
    let taken = StatusPage::first_where(StatusPage::slug.eq(slug))
        .await?
        .is_some_and(|page| Some(page.id) != except);
    if taken {
        let mut errors = InvalidInput::new();
        errors.add("slug", "Cette adresse est déjà utilisée.");
        return Err(errors.into());
    }

    Ok(())
}

async fn sync_monitors(page_id: i64, monitors: &[PageMonitorInput]) -> laravel::Result<()> {
    db::query!("DELETE FROM status_page_monitors WHERE status_page_id = {page_id}")
        .delete()
        .await?;

    let mut position = 0_i32;
    for entry in monitors {
        let Ok(monitor_id) = entry.monitor_id.parse::<Uuid>() else {
            continue;
        };
        if Monitor::find(monitor_id).await?.is_none() {
            continue;
        }
        let group_name = blank_to_none(&entry.group_name).unwrap_or_default();
        let display_name = blank_to_none(&entry.display_name);
        db::query!(
            "INSERT INTO status_page_monitors (status_page_id, monitor_id, group_name, display_name, position)
            VALUES ({page_id}, {monitor_id}, {group_name}, {display_name}, {position})
            ON CONFLICT DO NOTHING"
        )
        .insert()
        .await?;
        position += 1;
    }

    Ok(())
}

async fn manageable_site(user: &User, id: Option<i64>) -> laravel::Result<Option<Site>> {
    let Some(id) = id else {
        return Ok(None);
    };

    Ok(user
        .visible_sites()
        .await?
        .into_iter()
        .find(|(site, can_manage)| site.id == id && *can_manage)
        .map(|(site, _)| site))
}

/// Sites avec au moins un moniteur dont aucun moniteur n'apparaît encore sur une page de statut.
async fn uncovered_sites(user: &User) -> laravel::Result<Vec<Value>> {
    let covered: Vec<Uuid> = db::query!("SELECT DISTINCT monitor_id FROM status_page_monitors")
        .select_as()
        .await?;
    let monitors = Monitor::visible_to(user).await?;
    let sites = user.visible_sites().await?;

    Ok(sites
        .iter()
        .filter(|(_, can_manage)| *can_manage)
        .filter(|(site, _)| {
            let own: Vec<&Monitor> = monitors
                .iter()
                .filter(|monitor| monitor.site_id == Some(site.id))
                .collect();
            !own.is_empty() && own.iter().all(|monitor| !covered.contains(&monitor.id))
        })
        .map(|(site, _)| json!({ "id": site.id, "name": site.name }))
        .collect())
}

async fn monitor_options() -> laravel::Result<Vec<Value>> {
    Ok(Monitor::query()
        .order_by(Monitor::name)
        .get()
        .await?
        .iter()
        .map(|monitor| json!({ "id": monitor.id, "name": monitor.name }))
        .collect())
}

pub fn announcement_json(announcement: &StatusAnnouncement) -> Value {
    json!({
        "id": announcement.id,
        "title": announcement.title,
        "body": announcement.body,
        "kind": announcement.kind,
        "publishedAt": announcement.published_at,
        "endedAt": announcement.ended_at,
    })
}

fn blank_to_none(value: &Option<String>) -> Option<String> {
    value
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
}
