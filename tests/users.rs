mod support;

use app::mail::Invitation;
use app::models::{Installation, Site, SiteRole, User};
use laravel::mail;
use laravel::testing::prelude::*;
use support::member;

#[laravel::test]
async fn administrators_invite_a_member_with_a_role_per_site(app: Application) -> laravel::Result<()> {
    Installation::factory().create().await?;
    let admin = User::factory().admin().create().await?;
    let blog = Site::factory().create().await?;
    let shop = Site::factory().create().await?;
    Site::factory().create().await?;
    let mail = mail::fake();

    app.post("/users")
        .acting_as(&admin)
        .json(json!({
            "name": "Camille",
            "email": "Camille@Example.com",
            "is_admin": false,
            "sites": [
                { "site_id": blog.id, "role": "viewer" },
                { "site_id": shop.id, "role": "manager" },
            ],
        }))
        .await
        .assert_redirect_to("/users");

    let camille = User::first_where(User::email.eq("camille@example.com"))
        .await?
        .expect("user invited");
    assert!(!camille.is_admin);
    assert!(camille.is_invited());
    assert_eq!(camille.role_on(&blog).await?, Some(SiteRole::Viewer));
    assert_eq!(camille.role_on(&shop).await?, Some(SiteRole::Manager));

    mail.assert_queued_where::<Invitation>(|queued| {
        queued.has_to("camille@example.com") && queued.mailable().url.contains("signature=")
    });

    app.get("/sites")
        .acting_as(&camille)
        .await
        .assert_inertia()
        .has_count("sites", 2);

    Ok(())
}

#[laravel::test]
async fn an_invitation_link_lets_the_person_choose_a_password_once(app: Application) -> laravel::Result<()> {
    Installation::factory().create().await?;
    let user = User::factory().invited().create().await?;
    let link = Invitation::url(&user)?;

    app.get(&link)
        .await
        .assert_inertia()
        .component("Auth/AcceptInvitation")
        .equals("email", user.email.as_str());

    app.put(&link)
        .form([
            ("password", "a-long-new-password"),
            ("password_confirmation", "a-long-new-password"),
        ])
        .await
        .assert_redirect_to("/sites")
        .assert_authenticated_as(&user);

    let user = User::find_or_fail(user.id).await?;
    assert!(!user.is_invited());
    assert!(user.email_verified_at.is_some());

    app.get(&link).await.assert_not_found();

    Ok(())
}

#[laravel::test]
async fn an_invitation_link_must_be_signed_and_recent(app: Application) -> laravel::Result<()> {
    Installation::factory().create().await?;
    let user = User::factory().invited().create().await?;
    let link = Invitation::url(&user)?;

    app.get(format!("/invitations/{}", user.id)).await.assert_forbidden();
    app.get(link.replace("signature=", "signature=0"))
        .await
        .assert_forbidden();

    app.travel(8.days());

    app.get(&link).await.assert_forbidden();

    Ok(())
}

#[laravel::test]
async fn members_cannot_manage_users(app: Application) -> laravel::Result<()> {
    Installation::factory().create().await?;
    let site = Site::factory().create().await?;
    let manager = member(&site, SiteRole::Manager).await?;
    let other = User::factory().create().await?;

    app.get("/users").acting_as(&manager).await.assert_forbidden();
    app.get("/users/create").acting_as(&manager).await.assert_forbidden();
    app.post("/users")
        .acting_as(&manager)
        .json(json!({ "name": "Intrus", "email": "intrus@example.com", "is_admin": true }))
        .await
        .assert_forbidden();
    app.put(format!("/users/{}", manager.id))
        .acting_as(&manager)
        .json(json!({ "name": manager.name, "email": manager.email, "is_admin": true }))
        .await
        .assert_forbidden();
    app.delete(format!("/users/{}", other.id))
        .acting_as(&manager)
        .await
        .assert_not_found();

    assert!(!User::find_or_fail(manager.id).await?.is_admin);
    assert_eq!(User::query().count().await?, 2);

    Ok(())
}

#[laravel::test]
async fn administrators_change_the_access_of_a_user(app: Application) -> laravel::Result<()> {
    Installation::factory().create().await?;
    let admin = User::factory().admin().create().await?;
    let blog = Site::factory().create().await?;
    let shop = Site::factory().create().await?;
    let user = member(&blog, SiteRole::Manager).await?;

    app.put(format!("/users/{}", user.id))
        .acting_as(&admin)
        .json(json!({
            "name": user.name,
            "email": user.email,
            "is_admin": false,
            "sites": [{ "site_id": shop.id, "role": "viewer" }],
        }))
        .await
        .assert_redirect_to("/users");

    assert_eq!(user.role_on(&blog).await?, None);
    assert_eq!(user.role_on(&shop).await?, Some(SiteRole::Viewer));

    app.put(format!("/users/{}", user.id))
        .acting_as(&admin)
        .json(json!({
            "name": user.name,
            "email": user.email,
            "is_admin": true,
            "sites": [{ "site_id": shop.id, "role": "viewer" }],
        }))
        .await
        .assert_redirect_to("/users");

    let user = User::find_or_fail(user.id).await?;
    assert!(user.is_admin);
    assert_eq!(user.role_on(&shop).await?, None);

    Ok(())
}

#[laravel::test]
async fn administrators_keep_their_own_access(app: Application) -> laravel::Result<()> {
    Installation::factory().create().await?;
    let admin = User::factory().admin().create().await?;

    app.put(format!("/users/{}", admin.id))
        .acting_as(&admin)
        .json(json!({ "name": admin.name, "email": admin.email, "is_admin": false }))
        .await
        .assert_invalid(&["is_admin"]);
    app.delete(format!("/users/{}", admin.id))
        .acting_as(&admin)
        .await
        .assert_forbidden();

    assert!(User::find_or_fail(admin.id).await?.is_admin);

    Ok(())
}

#[laravel::test]
async fn deleting_a_user_keeps_the_sites_they_managed(app: Application) -> laravel::Result<()> {
    Installation::factory().create().await?;
    let admin = User::factory().admin().create().await?;
    let site = Site::factory().create().await?;
    let manager = member(&site, SiteRole::Manager).await?;

    app.delete(format!("/users/{}", manager.id))
        .acting_as(&admin)
        .await
        .assert_redirect_to("/users");

    assert!(User::find(manager.id).await?.is_none());
    assert!(Site::find(site.id).await?.is_some());

    Ok(())
}

#[laravel::test]
async fn the_user_list_offers_the_link_of_pending_invitations(app: Application) -> laravel::Result<()> {
    Installation::factory().create().await?;
    let admin = User::factory().admin().create().await?;
    let site = Site::factory().create().await?;
    let invited = User::factory().invited().create().await?;
    member(&site, SiteRole::Viewer).await?;

    app.get("/users")
        .acting_as(&admin)
        .await
        .assert_inertia()
        .component("Users/Index")
        .has_count("users", 3)
        .satisfies("users", |users: Vec<serde_json::Value>| {
            users.iter().any(|user| {
                user["id"] == invited.id
                    && user["invitationUrl"]
                        .as_str()
                        .is_some_and(|url| url.contains("signature="))
            }) && users.iter().any(|user| user["sites"][0]["role"] == "viewer")
        });

    Ok(())
}
