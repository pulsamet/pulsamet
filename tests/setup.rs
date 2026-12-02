use app::models::{Installation, User};
use laravel::testing::prelude::*;

const SETUP_FORM: [(&str, &str); 4] = [
    ("name", "Ada"),
    ("email", "ada@example.com"),
    ("password", "a-long-password"),
    ("password_confirmation", "a-long-password"),
];

#[laravel::test]
async fn web_pages_redirect_to_setup_until_the_instance_is_initialized(app: Application) {
    app.get("/login").await.assert_redirect_to("/setup");
    app.get("/sites").await.assert_redirect_to("/setup");
    app.get("/setup").await.assert_ok();
}

#[laravel::test]
async fn setup_creates_the_administrator_and_locks_the_wizard(app: Application) -> laravel::Result<()> {
    app.post("/setup")
        .form(SETUP_FORM)
        .await
        .assert_redirect_to("/sites/create");

    let admin = User::first_where(User::email.eq("ada@example.com"))
        .await?
        .expect("admin created");
    assert!(admin.is_admin);
    assert!(Installation::is_initialized().await?);

    app.get("/setup").await.assert_not_found();
    app.post("/setup").form(SETUP_FORM).await.assert_not_found();

    Ok(())
}

#[laravel::test]
async fn setup_logs_the_administrator_in(app: Application) -> laravel::Result<()> {
    let response = app.post("/setup").form(SETUP_FORM).await;

    let admin = User::first_where(User::email.eq("ada@example.com"))
        .await?
        .expect("admin created");
    response.assert_authenticated_as(&admin);

    Ok(())
}

#[laravel::test]
async fn setup_requires_a_password_of_twelve_characters(app: Application) -> laravel::Result<()> {
    app.post("/setup")
        .form([
            ("name", "Ada"),
            ("email", "ada@example.com"),
            ("password", "short"),
            ("password_confirmation", "short"),
        ])
        .await
        .assert_invalid(&["password"]);

    assert!(!Installation::is_initialized().await?);

    Ok(())
}

#[laravel::test]
async fn setup_stays_locked_even_when_every_user_is_deleted(app: Application) -> laravel::Result<()> {
    Installation::factory().create().await?;
    assert_eq!(User::query().count().await?, 0);

    app.get("/setup").await.assert_not_found();
    app.post("/setup").form(SETUP_FORM).await.assert_not_found();
    assert_eq!(User::query().count().await?, 0);

    Ok(())
}
