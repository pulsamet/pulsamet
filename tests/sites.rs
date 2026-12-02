use app::models::{Installation, Site, SiteDomain, User};
use laravel::model::create;
use laravel::queue;
use laravel::testing::prelude::*;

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
async fn users_can_create_a_site(app: Application) -> laravel::Result<()> {
    Installation::factory().create().await?;
    let user = User::factory().create().await?;

    app.post("/sites")
        .acting_as(&user)
        .form(site_form())
        .await
        .assert_redirect();

    let site = Site::first_where(Site::user_id.eq(user.id))
        .await?
        .expect("site created");
    assert_eq!(site.name, "Mon blog");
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
async fn the_edit_page_shows_the_install_snippet_and_last_event(app: Application) -> laravel::Result<()> {
    Installation::factory().create().await?;
    let user = User::factory().create().await?;
    let site = Site::factory().for_(Site::user, &user).create().await?;

    app.get(format!("/sites/{}/edit", site.id))
        .acting_as(&user)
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
async fn users_can_update_a_site_and_replace_its_domains(app: Application) -> laravel::Result<()> {
    Installation::factory().create().await?;
    let user = User::factory().create().await?;
    let site = Site::factory().for_(Site::user, &user).create().await?;
    SiteDomain::factory().for_(SiteDomain::site, &site).create().await?;

    app.put(format!("/sites/{}", site.id))
        .acting_as(&user)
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
async fn users_can_delete_their_site(app: Application) -> laravel::Result<()> {
    Installation::factory().create().await?;
    let user = User::factory().create().await?;
    let site = Site::factory().for_(Site::user, &user).create().await?;
    SiteDomain::factory().for_(SiteDomain::site, &site).create().await?;
    let _queue = queue::fake();

    app.delete(format!("/sites/{}", site.id))
        .acting_as(&user)
        .await
        .assert_redirect_to("/sites");

    assert!(Site::find(site.id).await?.is_none());
    assert_eq!(SiteDomain::query().count().await?, 0);

    Ok(())
}

#[laravel::test]
async fn the_index_lists_only_the_users_own_sites(app: Application) -> laravel::Result<()> {
    Installation::factory().create().await?;
    let user = User::factory().create().await?;
    let mine = Site::factory().for_(Site::user, &user).create().await?;
    Site::factory().create().await?;

    app.get("/sites")
        .acting_as(&user)
        .await
        .assert_inertia()
        .component("Sites/Index")
        .has_count("sites", 1)
        .equals("sites.0.id", mine.id);

    Ok(())
}

#[laravel::test]
async fn an_invalid_domain_or_timezone_is_rejected(app: Application) -> laravel::Result<()> {
    Installation::factory().create().await?;
    let user = User::factory().create().await?;

    for domain in [
        "https://example.com",
        "example.com/blog",
        "exa mple.com",
        "-example.com",
    ] {
        app.post("/sites")
            .acting_as(&user)
            .form([("name", "Blog"), ("domain", domain), ("timezone", "UTC")])
            .await
            .assert_invalid(&["domain"]);
    }

    app.post("/sites")
        .acting_as(&user)
        .form([
            ("name", "Blog"),
            ("domain", "example.com"),
            ("timezone", "Mars/Olympus"),
        ])
        .await
        .assert_invalid(&["timezone"]);

    app.post("/sites")
        .acting_as(&user)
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
async fn a_site_of_another_account_is_invisible_and_untouchable(app: Application) -> laravel::Result<()> {
    Installation::factory().create().await?;
    let intruder = User::factory().create().await?;
    let owner = User::factory().create().await?;
    let site = create!(Site::factory() { user: &owner, name: "Secret" }).await?;
    let path = format!("/sites/{}", site.id);

    app.get(format!("{path}/edit"))
        .acting_as(&intruder)
        .await
        .assert_not_found();
    app.get(&path).acting_as(&intruder).await.assert_not_found();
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
    let owner = User::factory().create().await?;
    let site = Site::factory().for_(Site::user, &owner).create().await?;

    app.put(format!("/sites/{}", site.id))
        .acting_as(&intruder)
        .form([("name", ""), ("domain", "not a domain"), ("timezone", "UTC")])
        .await
        .assert_not_found();

    Ok(())
}
