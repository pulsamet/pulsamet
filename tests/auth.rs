use app::models::{Installation, User};
use laravel::auth::ResetPasswordEmail;
use laravel::mail;
use laravel::model::create;
use laravel::testing::prelude::*;

#[laravel::test]
async fn users_can_log_in(app: Application) -> laravel::Result<()> {
    Installation::factory().create().await?;
    let user = create!(User::factory() { password: "a-long-password" }).await?;

    app.post("/login")
        .form([
            ("email", user.email.as_str()),
            ("password", "a-long-password"),
            ("remember", "true"),
        ])
        .await
        .assert_redirect_to("/sites")
        .assert_authenticated_as(&user);

    Ok(())
}

#[laravel::test]
async fn a_wrong_password_is_rejected(app: Application) -> laravel::Result<()> {
    Installation::factory().create().await?;
    let user = User::factory().create().await?;

    app.post("/login")
        .form([("email", user.email.as_str()), ("password", "not-the-password")])
        .await
        .assert_invalid(&["email"])
        .assert_guest();

    Ok(())
}

#[laravel::test]
async fn login_is_rate_limited_after_repeated_failures(app: Application) -> laravel::Result<()> {
    Installation::factory().create().await?;
    let user = User::factory().create().await?;

    for _ in 0..5 {
        app.post("/login")
            .form([("email", user.email.as_str()), ("password", "not-the-password")])
            .await
            .assert_invalid(&["email"]);
    }

    app.post("/login")
        .form([("email", user.email.as_str()), ("password", "password")])
        .await
        .assert_too_many_requests();

    Ok(())
}

#[laravel::test]
async fn public_registration_is_disabled_by_default(app: Application) -> laravel::Result<()> {
    Installation::factory().create().await?;

    app.get("/register").await.assert_not_found();
    app.post("/register")
        .form([
            ("name", "Eve"),
            ("email", "eve@example.com"),
            ("password", "a-long-password"),
            ("password_confirmation", "a-long-password"),
        ])
        .await
        .assert_not_found();

    assert!(User::first_where(User::email.eq("eve@example.com")).await?.is_none());

    Ok(())
}

#[laravel::test]
async fn guests_are_sent_to_the_login_page(app: Application) -> laravel::Result<()> {
    Installation::factory().create().await?;

    app.get("/").await.assert_redirect_to("/sites");
    app.get("/sites").await.assert_redirect_to("/login");

    Ok(())
}

#[laravel::test]
async fn users_can_log_out(app: Application) -> laravel::Result<()> {
    Installation::factory().create().await?;
    let user = User::factory().create().await?;

    let response = app.post("/logout").acting_as(&user).await;

    response.assert_redirect_to("/login").assert_guest();

    Ok(())
}

#[laravel::test]
async fn users_can_reset_their_password(app: Application) -> laravel::Result<()> {
    Installation::factory().create().await?;
    let mail = mail::fake();
    let user = User::factory().create().await?;

    app.post("/forgot-password")
        .form([("email", user.email.as_str())])
        .await
        .assert_redirect();

    let emails = mail.queued::<ResetPasswordEmail>();
    let token = emails[0].mailable().token.clone();

    app.post("/reset-password")
        .form([
            ("token", token.as_str()),
            ("email", user.email.as_str()),
            ("password", "a-brand-new-password"),
            ("password_confirmation", "a-brand-new-password"),
        ])
        .await
        .assert_redirect_to("/login");

    app.post("/login")
        .form([("email", user.email.as_str()), ("password", "a-brand-new-password")])
        .await
        .assert_authenticated_as(&user);

    Ok(())
}

#[laravel::test]
async fn an_unknown_email_gets_no_reset_link_and_no_hint(app: Application) -> laravel::Result<()> {
    Installation::factory().create().await?;
    let mail = mail::fake();

    app.post("/forgot-password")
        .form([("email", "nobody@example.com")])
        .await
        .assert_redirect();

    mail.assert_nothing_sent();

    Ok(())
}
