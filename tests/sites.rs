mod support;

use app::models::{
    ChannelSettings, ChannelType, Installation, Monitor, NotificationChannel, Site, SiteDomain, SiteMember, SiteRole,
    User,
};
use laravel::model::{create, joined, update};
use laravel::queue;
use laravel::testing::prelude::*;
use support::member;

fn site_form<'a>() -> [(&'a str, &'a str); 6] {
    [
        ("name", "Mon blog"),
        ("domain", "Blog.Example.COM"),
        ("additional_domains", "www.example.com\n*.example.org\nwww.example.com"),
        ("timezone", "Europe/Paris"),
        ("excluded_paths", "/admin/*\n/preview/*"),
        ("engagement_events", "signup\npurchase"),
    ]
}

#[laravel::test]
async fn administrators_can_create_a_site(app: Application) -> laravel::Result<()> {
    Installation::factory().create().await?;
    let admin = User::factory().admin().create().await?;

    app.post("/sites")
        .acting_as(&admin)
        .form(site_form())
        .await
        .assert_redirect();

    let site = Site::first_where(Site::name.eq("Mon blog"))
        .await?
        .expect("site created");
    assert_eq!(site.domain, "blog.example.com");
    assert_eq!(site.timezone, "Europe/Paris");
    assert_eq!(*site.excluded_paths, ["/admin/*", "/preview/*"]);
    assert_eq!(*site.engagement_events, ["signup", "purchase"]);
    assert_eq!(site.public_id.len(), 10);
    assert!(
        site.public_id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
    );
    assert_eq!(
        site.allowed_hosts().await?,
        ["blog.example.com", "*.example.org", "www.example.com"]
    );

    Ok(())
}

#[laravel::test]
async fn creating_a_site_can_monitor_its_availability(app: Application) -> laravel::Result<()> {
    Installation::factory().create().await?;
    let admin = User::factory().admin().create().await?;
    let _queue = queue::fake();

    app.post("/sites")
        .acting_as(&admin)
        .form(site_form().into_iter().chain([("monitor", "true")]).collect::<Vec<_>>())
        .await
        .assert_redirect();

    let site = Site::first_where(Site::name.eq("Mon blog"))
        .await?
        .expect("site created");
    let monitor = Monitor::first_where(Monitor::site_id.eq(site.id))
        .await?
        .expect("monitor created");
    assert_eq!(monitor.name, "Mon blog");
    assert_eq!(monitor.url.as_deref(), Some("https://blog.example.com/"));

    Ok(())
}

#[laravel::test]
async fn a_site_without_the_option_has_no_monitor(app: Application) -> laravel::Result<()> {
    Installation::factory().create().await?;
    let admin = User::factory().admin().create().await?;
    let _queue = queue::fake();

    app.post("/sites")
        .acting_as(&admin)
        .form(site_form())
        .await
        .assert_redirect();

    assert_eq!(Monitor::query().count().await?, 0);

    Ok(())
}

#[laravel::test]
async fn the_site_is_created_even_when_its_monitor_is_refused(app: Application) -> laravel::Result<()> {
    Installation::factory().create().await?;
    let admin = User::factory().admin().create().await?;
    let _queue = queue::fake();

    app.post("/sites")
        .acting_as(&admin)
        .form([
            ("name", "Interne"),
            ("domain", "127.0.0.1"),
            ("timezone", "UTC"),
            ("monitor", "true"),
        ])
        .await
        .assert_redirect();

    assert_eq!(Site::query().count().await?, 1);
    assert_eq!(Monitor::query().count().await?, 0);

    Ok(())
}

#[laravel::test]
async fn members_cannot_create_a_site(app: Application) -> laravel::Result<()> {
    Installation::factory().create().await?;
    let user = User::factory().create().await?;

    app.get("/sites/create").acting_as(&user).await.assert_forbidden();
    app.post("/sites")
        .acting_as(&user)
        .form(site_form())
        .await
        .assert_forbidden();

    assert_eq!(Site::query().count().await?, 0);

    Ok(())
}

#[laravel::test]
async fn the_edit_page_shows_the_install_snippet_and_last_event(app: Application) -> laravel::Result<()> {
    Installation::factory().create().await?;
    let site = Site::factory().create().await?;
    let manager = member(&site, SiteRole::Manager).await?;

    app.get(format!("/sites/{}/edit", site.id))
        .acting_as(&manager)
        .await
        .assert_inertia()
        .component("Sites/Edit")
        .equals("site.publicId", site.public_id.as_str())
        .equals("site.lastEventAt", serde_json::Value::Null)
        .satisfies("snippet", |snippet: String| {
            snippet.contains("/pulsamet.js") && snippet.contains(&format!("data-site=\"{}\"", site.public_id))
        });

    Ok(())
}

#[laravel::test]
async fn managers_can_update_a_site_and_replace_its_domains(app: Application) -> laravel::Result<()> {
    Installation::factory().create().await?;
    let site = Site::factory().create().await?;
    SiteDomain::factory().for_(SiteDomain::site, &site).create().await?;
    let manager = member(&site, SiteRole::Manager).await?;

    app.put(format!("/sites/{}", site.id))
        .acting_as(&manager)
        .form(site_form())
        .await
        .assert_redirect();

    let site = Site::find_or_fail(site.id).await?;
    assert_eq!(site.name, "Mon blog");
    assert_eq!(
        site.allowed_hosts().await?,
        ["blog.example.com", "*.example.org", "www.example.com"]
    );

    Ok(())
}

#[laravel::test]
async fn viewers_see_the_statistics_but_cannot_change_the_site(app: Application) -> laravel::Result<()> {
    Installation::factory().create().await?;
    let site = create!(Site::factory() { name: "Lecture" }).await?;
    let viewer = member(&site, SiteRole::Viewer).await?;
    let path = format!("/sites/{}", site.id);

    app.get(&path).acting_as(&viewer).await.assert_redirect();
    app.get(format!("{path}/edit"))
        .acting_as(&viewer)
        .await
        .assert_forbidden();
    app.put(&path)
        .acting_as(&viewer)
        .form(site_form())
        .await
        .assert_forbidden();
    app.delete(format!("{path}/instant-sessions"))
        .acting_as(&viewer)
        .await
        .assert_forbidden();

    assert_eq!(Site::find_or_fail(site.id).await?.name, "Lecture");

    Ok(())
}

#[laravel::test]
async fn only_administrators_can_delete_a_site(app: Application) -> laravel::Result<()> {
    Installation::factory().create().await?;
    let site = Site::factory().create().await?;
    SiteDomain::factory().for_(SiteDomain::site, &site).create().await?;
    let manager = member(&site, SiteRole::Manager).await?;
    let admin = User::factory().admin().create().await?;
    let _queue = queue::fake();

    app.delete(format!("/sites/{}", site.id))
        .acting_as(&manager)
        .await
        .assert_forbidden();

    app.delete(format!("/sites/{}", site.id))
        .acting_as(&admin)
        .await
        .assert_redirect_to("/sites");

    assert!(Site::find(site.id).await?.is_none());
    assert_eq!(SiteDomain::query().count().await?, 0);

    Ok(())
}

#[laravel::test]
async fn members_see_only_their_sites_and_administrators_see_all(app: Application) -> laravel::Result<()> {
    Installation::factory().create().await?;
    let managed = create!(Site::factory() { name: "A" }).await?;
    let viewed = create!(Site::factory() { name: "B" }).await?;
    create!(Site::factory() { name: "C" }).await?;
    let user = member(&managed, SiteRole::Manager).await?;
    viewed
        .members()
        .attach((&user, joined!(SiteMember { role: SiteRole::Viewer })))
        .await?;
    let admin = User::factory().admin().create().await?;

    app.get("/sites")
        .acting_as(&user)
        .await
        .assert_inertia()
        .component("Sites/Index")
        .has_count("sites", 2)
        .equals("sites.0.id", managed.id)
        .equals("sites.0.canManage", true)
        .equals("sites.1.id", viewed.id)
        .equals("sites.1.canManage", false);

    app.get("/sites")
        .acting_as(&admin)
        .await
        .assert_inertia()
        .has_count("sites", 3)
        .equals("sites.2.canManage", true);

    Ok(())
}

#[laravel::test]
async fn an_invalid_domain_or_timezone_is_rejected(app: Application) -> laravel::Result<()> {
    Installation::factory().create().await?;
    let admin = User::factory().admin().create().await?;

    for domain in [
        "https://example.com",
        "example.com/blog",
        "exa mple.com",
        "-example.com",
    ] {
        app.post("/sites")
            .acting_as(&admin)
            .form([("name", "Blog"), ("domain", domain), ("timezone", "UTC")])
            .await
            .assert_invalid(&["domain"]);
    }

    app.post("/sites")
        .acting_as(&admin)
        .form([
            ("name", "Blog"),
            ("domain", "example.com"),
            ("timezone", "Mars/Olympus"),
        ])
        .await
        .assert_invalid(&["timezone"]);

    app.post("/sites")
        .acting_as(&admin)
        .form([
            ("name", "Blog"),
            ("domain", "example.com"),
            ("timezone", "UTC"),
            ("additional_domains", "ok.example.com\nhttp://bad.example.com"),
            ("excluded_paths", "admin"),
        ])
        .await
        .assert_invalid(&["additional_domains", "excluded_paths"]);

    assert_eq!(Site::query().count().await?, 0);

    Ok(())
}

#[laravel::test]
async fn a_site_the_user_has_no_access_to_is_invisible_and_untouchable(app: Application) -> laravel::Result<()> {
    Installation::factory().create().await?;
    let intruder = User::factory().create().await?;
    let site = create!(Site::factory() { name: "Secret" }).await?;
    member(&site, SiteRole::Manager).await?;
    let path = format!("/sites/{}", site.id);

    app.get(format!("{path}/edit"))
        .acting_as(&intruder)
        .await
        .assert_not_found();
    app.get(&path).acting_as(&intruder).await.assert_not_found();
    app.get(format!("{path}/overview"))
        .acting_as(&intruder)
        .await
        .assert_not_found();
    app.put(&path)
        .acting_as(&intruder)
        .form(site_form())
        .await
        .assert_not_found();
    app.delete(&path).acting_as(&intruder).await.assert_not_found();

    let site = Site::find_or_fail(site.id).await?;
    assert_eq!(site.name, "Secret");

    Ok(())
}

#[laravel::test]
async fn an_unknown_site_updated_with_invalid_input_is_also_a_plain_404(app: Application) -> laravel::Result<()> {
    Installation::factory().create().await?;
    let intruder = User::factory().create().await?;
    let site = Site::factory().create().await?;

    app.put(format!("/sites/{}", site.id))
        .acting_as(&intruder)
        .form([("name", ""), ("domain", "not a domain"), ("timezone", "UTC")])
        .await
        .assert_not_found();

    Ok(())
}

#[laravel::test]
async fn the_checklist_of_a_bare_site_has_nothing_done(app: Application) -> laravel::Result<()> {
    Installation::factory().create().await?;
    let site = Site::factory().create().await?;
    let manager = member(&site, SiteRole::Manager).await?;

    app.get(format!("/sites/{}/edit", site.id))
        .acting_as(&manager)
        .await
        .assert_inertia()
        .component("Sites/Edit")
        .equals("checklist.done", 0)
        .equals("checklist.total", 5)
        .equals("checklist.items.0.key", "script")
        .equals("checklist.items.1.href", format!("/monitors/create?site={}", site.id));

    Ok(())
}

#[laravel::test]
async fn the_checklist_follows_monitors_channels_and_cloudflare(app: Application) -> laravel::Result<()> {
    Installation::factory().create().await?;
    let mut site = Site::factory().create().await?;
    update!(site {
        last_event_at: Some(laravel::time::Timestamp::now())
    })
    .await?;
    let manager = member(&site, SiteRole::Manager).await?;

    let mut monitor = Monitor::factory().create().await?;
    update!(monitor {
        site_id: Some(site.id),
        domain_check_enabled: true,
        behind_cloudflare: true
    })
    .await?;
    let channel = create!(NotificationChannel {
        name: "Astreinte",
        kind: ChannelType::Discord,
        settings: (ChannelSettings {
            webhook_url: Some("https://discord.com/api/webhooks/1/secret".to_owned()),
            ..ChannelSettings::default()
        }),
        enabled: true,
        is_default: false,
        weekly_digest: false,
    })
    .await?;
    monitor.channels().attach(&channel).await?;

    app.get(format!("/sites/{}/edit", site.id))
        .acting_as(&manager)
        .await
        .assert_inertia()
        .component("Sites/Edit")
        .equals("checklist.total", 6)
        .equals("checklist.done", 5)
        .equals("checklist.cloudflareMonitors.0", monitor.name.as_str())
        .equals("checklist.items.4.key", "alerts")
        .equals("checklist.items.4.done", true)
        .equals("checklist.items.5.key", "cloudflare")
        .equals("checklist.items.5.done", false);

    Ok(())
}
