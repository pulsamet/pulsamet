mod support;

use app::models::{Site, SiteRole};
use laravel::testing::prelude::*;
use support::{FIREFOX, member, page_url, pageview, site};

const VISITOR_IP: [u8; 4] = [203, 0, 113, 7];

fn signup(site: &Site) -> serde_json::Value {
    json!({
        "name": "inscription",
        "url": page_url(site, "/inscription?offre=premium"),
        "ip": "203.0.113.7",
        "user_agent": FIREFOX,
        "props": { "offre": "premium" },
    })
}

#[laravel::test]
async fn managers_generate_a_server_key_shown_only_once(app: Application) -> laravel::Result<()> {
    let site = site().await?;
    let manager = member(&site, SiteRole::Manager).await?;
    let viewer = member(&site, SiteRole::Viewer).await?;
    let path = format!("/sites/{}/server-key", site.id);

    app.post(&path).acting_as(&viewer).await.assert_forbidden();
    app.post(&path)
        .acting_as(&manager)
        .from(&format!("/sites/{}/edit", site.id))
        .await
        .assert_redirect_back();

    let site = Site::find_or_fail(site.id).await?;
    let hint = site.server_key_hint.clone().expect("a key hint");
    assert!(hint.starts_with("psk_"));

    app.get(format!("/sites/{}/edit", site.id))
        .acting_as(&manager)
        .with_session(json!({ "newServerKey": "psk_shown-once" }))
        .await
        .assert_inertia()
        .equals("serverKey.hint", hint.as_str())
        .equals("newServerKey", "psk_shown-once");

    app.delete(&path).acting_as(&manager).await.assert_redirect();
    assert!(Site::find_or_fail(site.id).await?.server_key_hint.is_none());

    Ok(())
}

#[laravel::test]
async fn a_backend_event_joins_the_visit_started_in_the_browser(app: Application) -> laravel::Result<()> {
    let mut site = site().await?;
    let key = site.regenerate_server_key().await?;

    app.post("/api/v1/collect")
        .header("content-type", "text/plain")
        .header("user-agent", FIREFOX)
        .with_ip(VISITOR_IP)
        .body(pageview(&site, &page_url(&site, "/")))
        .await
        .assert_status(202);
    app.post("/api/v1/events")
        .token(&key)
        .with_ip([198, 51, 100, 1])
        .json(signup(&site))
        .await
        .assert_status(202);

    let rows = laravel::db::query!("SELECT visitor_key, payload::text AS payload FROM event_buffer ORDER BY id")
        .select()
        .await?;
    assert_eq!(rows.len(), 2);
    assert_eq!(
        rows[0].try_get::<i64>("visitor_key")?,
        rows[1].try_get::<i64>("visitor_key")?
    );
    let payload: String = rows[1].try_get("payload")?;
    assert!(payload.contains("\"inscription\"") && payload.contains("\"premium\""));
    assert!(payload.contains("\"from_server\": true"));

    Ok(())
}

#[laravel::test]
async fn backend_events_need_the_sites_current_key(app: Application) -> laravel::Result<()> {
    let mut site = site().await?;
    let old_key = site.regenerate_server_key().await?;
    site.regenerate_server_key().await?;

    app.post("/api/v1/events").json(signup(&site)).await.assert_status(401);
    app.post("/api/v1/events")
        .token(&old_key)
        .json(signup(&site))
        .await
        .assert_status(401);

    app.assert_database_count("event_buffer", 0).await;

    Ok(())
}

#[laravel::test]
async fn refused_backend_events_say_why(app: Application) -> laravel::Result<()> {
    let mut site = site().await?;
    let key = site.regenerate_server_key().await?;
    let mut foreign = signup(&site);
    foreign["url"] = json!("https://evil.test/");
    let mut without_ip = signup(&site);
    without_ip.as_object_mut().unwrap().remove("ip");

    app.post("/api/v1/events")
        .token(&key)
        .json(foreign)
        .await
        .assert_status(422)
        .assert_json_path("message", "Le domaine de l'URL n'est pas autorisé pour ce site.");
    app.post("/api/v1/events")
        .token(&key)
        .json(without_ip)
        .await
        .assert_invalid(&["ip"]);

    app.assert_database_count("event_buffer", 0).await;

    Ok(())
}

#[laravel::test]
async fn backend_events_from_bots_are_kept_apart(app: Application) -> laravel::Result<()> {
    let mut site = site().await?;
    let key = site.regenerate_server_key().await?;
    let mut from_bot = signup(&site);
    from_bot["user_agent"] = json!("Mozilla/5.0 (compatible; Googlebot/2.1)");

    app.post("/api/v1/events")
        .token(&key)
        .json(from_bot)
        .await
        .assert_status(202);

    app.assert_database_count("event_buffer", 0).await;
    app.assert_database_has(
        "bot_hits",
        json!({ "bot": "Googlebot", "path": "/inscription", "ip": "203.0.113.7" }),
    )
    .await;

    Ok(())
}
