use app::models::{Installation, User};
use laravel::testing::prelude::*;

#[laravel::test]
async fn members_read_the_documentation_bundled_with_their_version(app: Application) -> laravel::Result<()> {
    Installation::factory().create().await?;
    let member = User::factory().create().await?;

    app.get("/docs")
        .acting_as(&member)
        .await
        .assert_redirect_to("/docs/installation");
    app.get("/docs/installation")
        .acting_as(&member)
        .await
        .assert_inertia()
        .component("Documentation")
        .equals("page.title", "Installation")
        .equals("navigation.0.pages.0.slug", "installation");
    app.get("/docs/unknown").acting_as(&member).await.assert_status(404);

    Ok(())
}
