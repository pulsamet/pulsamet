use app::models::{Installation, User};
use laravel::testing::prelude::*;

#[laravel::test]
async fn an_administrator_can_be_created_from_the_console(app: Application) -> laravel::Result<()> {
    app.command("user:create-admin --name Grace --email Grace@Example.com")
        .expects_password("Mot de passe (12 caractères minimum)", "a-long-password")
        .await
        .assert_successful();

    let admin = User::first_where(User::email.eq("grace@example.com"))
        .await?
        .expect("admin created");
    assert!(admin.is_admin);

    Ok(())
}

#[laravel::test]
async fn a_short_console_password_creates_nothing(app: Application) -> laravel::Result<()> {
    app.command("user:create-admin --name Grace --email grace@example.com")
        .expects_password("Mot de passe (12 caractères minimum)", "short")
        .await
        .assert_failed();

    assert_eq!(User::query().count().await?, 0);

    Ok(())
}

#[laravel::test]
async fn a_generated_password_is_printed_once_and_works(app: Application) -> laravel::Result<()> {
    Installation::factory().create().await?;
    let user = User::factory().create().await?;

    let result = app
        .command(&format!("user:reset-password {} --generate", user.email))
        .await;
    result.assert_successful();
    let password = result.output().trim().to_owned();
    assert_eq!(password.len(), 24);

    app.post("/login")
        .form([("email", user.email.as_str()), ("password", password.as_str())])
        .await
        .assert_authenticated_as(&user);

    Ok(())
}

#[laravel::test]
async fn an_unknown_email_cannot_be_reset(app: Application) {
    app.command("user:reset-password nobody@example.com --generate")
        .await
        .assert_failed()
        .assert_error_output_contains("Aucun utilisateur");
}
