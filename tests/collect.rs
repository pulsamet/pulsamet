mod support;

use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use support::{FIREFOX, page_url, pageview, site};

async fn collect(app: &Application, body: String, user_agent: &str) -> TestResponse {
    app.post("/api/v1/collect")
        .header("content-type", "text/plain")
        .header("user-agent", user_agent)
        .with_ip([203, 0, 113, 7])
        .body(body)
        .await
}

#[laravel::test]
async fn a_pageview_is_buffered_without_the_visitor_ip(app: Application) -> laravel::Result<()> {
    let site = site().await?;

    collect(
        &app,
        pageview(&site, &page_url(&site, "/pricing?token=secret#top")),
        FIREFOX,
    )
    .await
    .assert_status(202);

    app.assert_database_count("event_buffer", 1).await;
    let row = laravel::db::query!("SELECT payload::text AS payload, visitor_key FROM event_buffer")
        .select_one()
        .await?
        .expect("buffered event");
    let payload: String = row.try_get("payload")?;
    assert!(payload.contains("\"/pricing\""));
    assert!(!payload.contains("secret"));
    assert!(!payload.contains("203.0.113.7"));
    assert_ne!(row.try_get::<i64>("visitor_key")?, 0);

    Ok(())
}

#[laravel::test]
async fn a_retried_event_is_buffered_once(app: Application) -> laravel::Result<()> {
    let site = site().await?;
    let body = pageview(&site, &page_url(&site, "/"));

    collect(&app, body.clone(), FIREFOX).await.assert_status(202);
    collect(&app, body, FIREFOX).await.assert_status(202);

    app.assert_database_count("event_buffer", 1).await;

    Ok(())
}

#[laravel::test]
async fn the_same_visitor_gets_the_same_key_for_the_whole_day(app: Application) -> laravel::Result<()> {
    let site = site().await?;

    collect(&app, pageview(&site, &page_url(&site, "/a")), FIREFOX).await;
    collect(&app, pageview(&site, &page_url(&site, "/b")), FIREFOX).await;

    let keys = laravel::db::query!("SELECT COUNT(DISTINCT visitor_key) FROM event_buffer")
        .scalar::<i64>()
        .await?;
    assert_eq!(keys, Some(1));

    Ok(())
}

#[laravel::test]
async fn unwanted_events_are_acknowledged_but_not_stored(app: Application) -> laravel::Result<()> {
    let mut site = site().await?;
    laravel::model::update!(site {
        excluded_paths: laravel::db::Json(vec!["/admin*".to_owned()])
    })
    .await?;

    let foreign = pageview(&site, "https://evil.test/");
    let excluded = pageview(&site, &page_url(&site, "/admin/users"));
    let unknown_site = pageview(&site, &page_url(&site, "/")).replace(&site.public_id, "nosuchsite");

    collect(&app, foreign, FIREFOX).await.assert_status(202);
    collect(&app, excluded, FIREFOX).await.assert_status(202);
    collect(&app, unknown_site, FIREFOX).await.assert_status(202);

    app.assert_database_count("event_buffer", 0).await;

    Ok(())
}

#[laravel::test]
async fn bots_are_kept_apart_from_the_statistics(app: Application) -> laravel::Result<()> {
    let site = site().await?;
    let googlebot = "Mozilla/5.0 (compatible; Googlebot/2.1; +http://www.google.com/bot.html)";

    collect(&app, pageview(&site, &page_url(&site, "/docs?page=2")), googlebot)
        .await
        .assert_status(202);
    collect(&app, pageview(&site, "https://evil.test/"), googlebot)
        .await
        .assert_status(202);
    let left_untouched = pageview(&site, &page_url(&site, "/pricing")).replace("\"w\":", "\"bot\":\"idle\",\"w\":");
    collect(&app, left_untouched, FIREFOX).await.assert_status(202);

    app.assert_database_count("event_buffer", 0).await;
    app.assert_database_has(
        "bot_hits",
        json!({ "site_id": site.id, "bot": "Googlebot", "path": "/docs", "ip": "203.0.113.7", "user_agent": googlebot }),
    )
    .await;
    app.assert_database_has(
        "bot_hits",
        json!({ "bot": "Sans interaction", "path": "/pricing", "ip": "203.0.113.7", "user_agent": FIREFOX }),
    )
    .await;
    app.assert_database_count("bot_hits", 2).await;

    Ok(())
}

#[laravel::test]
async fn additional_domains_are_accepted(app: Application) -> laravel::Result<()> {
    let site = site().await?;

    collect(&app, pageview(&site, "https://shop.example.org/cart"), FIREFOX)
        .await
        .assert_status(202);

    app.assert_database_count("event_buffer", 1).await;

    Ok(())
}

#[laravel::test]
async fn malformed_payloads_are_rejected(app: Application) -> laravel::Result<()> {
    let site = site().await?;
    let without_uuid = pageview(&site, &page_url(&site, "/")).replace("\"id\":\"", "\"id\":\"x");

    collect(&app, "{not json".to_owned(), FIREFOX).await.assert_status(400);
    collect(&app, without_uuid, FIREFOX).await.assert_status(400);

    app.assert_database_count("event_buffer", 0).await;

    Ok(())
}

fn app_behind_a_cdn() -> Application {
    app::testing::configure()
        .with_env("TRUSTED_PROXIES", "10.0.0.0/8")
        .create()
}

async fn collect_from(
    app: &Application,
    site: &app::models::Site,
    peer: [u8; 4],
    country: &str,
) -> laravel::Result<String> {
    app.post("/api/v1/collect")
        .header("content-type", "text/plain")
        .header("user-agent", FIREFOX)
        .header("cf-ipcountry", country)
        .with_ip(peer)
        .body(pageview(site, &page_url(site, "/")))
        .await
        .assert_status(202);

    let country = laravel::db::query!("SELECT country FROM event_buffer ORDER BY id DESC LIMIT 1")
        .scalar::<String>()
        .await?
        .expect("buffered event");

    Ok(country)
}

#[laravel::test(app = app_behind_a_cdn)]
async fn the_country_resolved_by_a_trusted_cdn_is_kept(app: Application) -> laravel::Result<()> {
    let site = site().await?;

    assert_eq!(collect_from(&app, &site, [10, 0, 0, 2], "fr").await?, "FR");
    assert_eq!(collect_from(&app, &site, [10, 0, 0, 2], "XX").await?, "");

    Ok(())
}

#[laravel::test(app = app_behind_a_cdn)]
async fn a_country_header_from_an_untrusted_peer_is_ignored(app: Application) -> laravel::Result<()> {
    let site = site().await?;

    assert_eq!(collect_from(&app, &site, [203, 0, 113, 7], "FR").await?, "");

    Ok(())
}
