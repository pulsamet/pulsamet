use laravel::auth::Authenticated;
use laravel::db;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use serde_json::{Value, json};

use crate::http::dashboard::{Dashboard, DashboardQuery};
use crate::models::{Site, SitePolicy, User};

const LIST_LIMIT: i64 = 50;

#[derive(db::FromRow)]
struct BotRow {
    bot: String,
    hits: i64,
    pages: i64,
    last_seen_at: Timestamp,
}

#[derive(db::FromRow)]
struct PageRow {
    path: String,
    hits: i64,
}

#[derive(db::FromRow)]
struct AddressRow {
    ip: String,
    bots: String,
    hits: i64,
    last_seen_at: Timestamp,
}

#[derive(db::FromRow)]
struct HitRow {
    bot: String,
    path: String,
    ip: Option<String>,
    user_agent: Option<String>,
    occurred_at: Timestamp,
}

pub async fn show(
    Authenticated(user): Authenticated<User>,
    site: Site,
    Query(params): Query<DashboardQuery>,
) -> laravel::Result<Page> {
    user.authorize(SitePolicy::view, &site).await?;

    let dashboard = Dashboard::new(&site, params)?;
    let (site_id, timezone, from, to) = (site.id, site.timezone.clone(), dashboard.from, dashboard.to);

    Ok(inertia::render(
        "Dashboard/Bots",
        props! {
            site => dashboard.site(),
            period => dashboard.period(),
            stats => inertia::defer(async move || stats(site_id, &timezone, from, to).await),
        },
    ))
}

async fn stats(site_id: i64, timezone: &str, from: Date, to: Date) -> laravel::Result<Value> {
    let limit = LIST_LIMIT;

    let bots = db::query!(
        "SELECT bot, COUNT(*) AS hits, COUNT(DISTINCT path) AS pages, MAX(occurred_at) AS last_seen_at
        FROM bot_hits WHERE site_id = {site_id} AND (occurred_at AT TIME ZONE 'UTC' AT TIME ZONE {timezone})::date BETWEEN {from} AND {to}
        GROUP BY bot ORDER BY hits DESC, bot LIMIT {limit}"
    )
    .select_as::<BotRow>()
    .await?;
    let pages = db::query!(
        "SELECT path, COUNT(*) AS hits FROM bot_hits WHERE site_id = {site_id} AND (occurred_at AT TIME ZONE 'UTC' AT TIME ZONE {timezone})::date BETWEEN {from} AND {to}
        GROUP BY path ORDER BY hits DESC, path LIMIT {limit}"
    )
    .select_as::<PageRow>()
    .await?;
    let recent = db::query!(
        "SELECT bot, path, ip, user_agent, occurred_at FROM bot_hits WHERE site_id = {site_id} AND (occurred_at AT TIME ZONE 'UTC' AT TIME ZONE {timezone})::date BETWEEN {from} AND {to}
        ORDER BY occurred_at DESC, id DESC LIMIT {limit}"
    )
    .select_as::<HitRow>()
    .await?;
    let addresses = db::query!(
        "SELECT ip, COALESCE(string_agg(DISTINCT NULLIF(bot, ''), ', '), '') AS bots, COUNT(*) AS hits,
            MAX(occurred_at) AS last_seen_at
        FROM bot_hits WHERE ip IS NOT NULL AND site_id = {site_id} AND (occurred_at AT TIME ZONE 'UTC' AT TIME ZONE {timezone})::date BETWEEN {from} AND {to}
        GROUP BY ip ORDER BY hits DESC, ip LIMIT {limit}"
    )
    .select_as::<AddressRow>()
    .await?;
    let hits = db::query!("SELECT COUNT(*) FROM bot_hits WHERE site_id = {site_id} AND (occurred_at AT TIME ZONE 'UTC' AT TIME ZONE {timezone})::date BETWEEN {from} AND {to}")
        .scalar::<i64>()
        .await?
        .unwrap_or_default();

    Ok(json!({
        "hits": hits,
        "bots": bots.iter().map(|row| json!({
            "name": row.bot,
            "hits": row.hits,
            "pages": row.pages,
            "lastSeenAt": row.last_seen_at.as_millisecond(),
        })).collect::<Vec<_>>(),
        "pages": pages.iter().map(|row| json!({ "path": row.path, "hits": row.hits })).collect::<Vec<_>>(),
        "addresses": addresses.iter().map(|row| json!({
            "ip": row.ip,
            "bots": row.bots,
            "hits": row.hits,
            "lastSeenAt": row.last_seen_at.as_millisecond(),
        })).collect::<Vec<_>>(),
        "recent": recent.iter().map(|row| json!({
            "occurredAt": row.occurred_at.as_millisecond(),
            "bot": row.bot,
            "path": row.path,
            "ip": row.ip,
            "userAgent": row.user_agent,
        })).collect::<Vec<_>>(),
    }))
}
