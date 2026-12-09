use app::models::{Installation, User};
use app::updates;
use laravel::http::client;
use laravel::testing::prelude::*;
use serde_json::{Value, json};

fn release(tag: &str) -> Value {
    json!({
        "tag_name": tag,
        "html_url": format!("https://github.com/pulsamet/pulsamet/releases/tag/{tag}"),
        "published_at": "2027-01-15T09:30:00Z",
        "body": "### Nouveautés\r\n\r\n- Un bouton pour installer les mises à jour.\r\n",
    })
}

#[laravel::test]
async fn a_newer_release_is_announced_to_administrators_only(app: Application) -> laravel::Result<()> {
    Installation::factory().create().await?;
    let admin = User::factory().admin().create().await?;
    let member = User::factory().create().await?;
    let _http = client::fake().with(
        "api.github.com/repos/pulsamet/pulsamet/releases/latest",
        release("v99.0.0"),
    );

    updates::check().await?;

    app.get("/changelog")
        .acting_as(&admin)
        .await
        .assert_inertia()
        .equals("availableVersion", "99.0.0")
        .equals("update.version", "99.0.0")
        .equals("update.date", "2027-01-15")
        .equals("update.sections.0.title", "Nouveautés")
        .equals(
            "update.sections.0.items.0",
            "Un bouton pour installer les mises à jour.",
        );
    app.get("/sites")
        .acting_as(&member)
        .await
        .assert_inertia()
        .equals("availableVersion", Value::Null);

    Ok(())
}

#[laravel::test]
async fn the_installed_release_is_not_announced(app: Application) -> laravel::Result<()> {
    Installation::factory().create().await?;
    let admin = User::factory().admin().create().await?;
    let tag = concat!("v", env!("CARGO_PKG_VERSION"));
    let _http = client::fake().with("api.github.com/*", release(tag));

    updates::check().await?;

    app.get("/changelog")
        .acting_as(&admin)
        .await
        .assert_inertia()
        .equals("availableVersion", Value::Null)
        .equals("update", Value::Null);

    Ok(())
}

#[laravel::test]
async fn a_repository_without_release_is_not_an_error(_app: Application) -> laravel::Result<()> {
    let _http = client::fake().with("api.github.com/*", 404);

    updates::check().await?;

    assert!(updates::available().await?.is_none());

    Ok(())
}
