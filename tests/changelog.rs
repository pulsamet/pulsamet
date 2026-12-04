use app::models::{Installation, User};
use laravel::testing::prelude::*;

#[laravel::test]
async fn administrators_read_the_changes_of_the_installed_version_first(app: Application) -> laravel::Result<()> {
    Installation::factory().create().await?;
    let admin = User::factory().admin().create().await?;
    let member = User::factory().create().await?;

    app.get("/changelog")
        .acting_as(&admin)
        .await
        .assert_inertia()
        .equals("current", env!("CARGO_PKG_VERSION"))
        .equals("releases.0.version", env!("CARGO_PKG_VERSION"));
    app.get("/changelog").acting_as(&member).await.assert_status(403);

    Ok(())
}
