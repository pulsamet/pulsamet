use laravel::auth::Authenticated;
use laravel::db;
use laravel::inertia::{self, Page, props};
use laravel::model::{create, joined, update};
use laravel::prelude::*;
use laravel::str;
use laravel::validation::invalid;
use serde_json::{Value, json};

use crate::mail::Invitation;
use crate::models::{Site, SiteMember, SiteRole, User, UserPolicy};

pub mod invitation;

#[laravel::input]
#[validate(authorize(UserPolicy::create))]
pub struct StoreUser {
    #[validate(required, max_length(255))]
    name: String,
    #[transform(lowercase)]
    #[validate(required, email, max_length(255), unique(User::email))]
    email: String,
    #[serde(default)]
    is_admin: bool,
    #[validate(max_items(500))]
    #[serde(default)]
    sites: Vec<SiteAccess>,
}

#[laravel::input]
#[validate(authorize(UserPolicy::update, route("user")))]
pub struct UpdateUser {
    #[validate(required, max_length(255))]
    name: String,
    #[transform(lowercase)]
    #[validate(required, email, max_length(255), unique(User::email, ignore = route("user")))]
    email: String,
    #[serde(default)]
    is_admin: bool,
    #[validate(max_items(500))]
    #[serde(default)]
    sites: Vec<SiteAccess>,
}

#[laravel::input]
pub struct SiteAccess {
    #[validate(required, exists(Site::id))]
    site_id: i64,
    role: SiteRole,
}

pub async fn index(Authenticated(user): Authenticated<User>) -> laravel::Result<Page> {
    user.authorize(UserPolicy::view_any, ()).await?;

    let users = User::query()
        .with(User::sites)
        .order_by(User::name)
        .order_by(User::id)
        .get()
        .await?;

    let users = users
        .iter()
        .map(|member| summary(member, &user))
        .collect::<laravel::Result<Vec<_>>>()?;

    Ok(inertia::render("Users/Index", props! { users }))
}

pub async fn create(Authenticated(user): Authenticated<User>) -> laravel::Result<Page> {
    user.authorize(UserPolicy::create, ()).await?;

    Ok(inertia::render(
        "Users/Create",
        props! {
            user => json!({ "name": "", "email": "", "isAdmin": false, "sites": [] }),
            siteChoices => site_choices().await?,
        },
    ))
}

pub async fn store(
    Authenticated(admin): Authenticated<User>,
    Valid(input): Valid<StoreUser>,
) -> laravel::Result<Redirect> {
    let user = db::transaction(async |_| {
        let user = create!(User {
            name: &input.name,
            email: &input.email,
            password: str::random(40),
            is_admin: input.is_admin,
            invited_at: laravel::now(),
        })
        .await?;

        sync_sites(&user, input.is_admin, &input.sites).await?;

        Ok(user)
    })
    .await?;

    Invitation::send(&user, &admin).await?;

    Ok(redirect!(index).with(
        "status",
        format!(
            "{} a été invité. Le lien d'invitation lui a été envoyé par e-mail et reste copiable ici pendant 7 jours.",
            user.name
        ),
    ))
}

pub async fn edit(Authenticated(admin): Authenticated<User>, mut user: User) -> laravel::Result<Page> {
    admin.authorize(UserPolicy::update, &user).await?;

    user.load(User::sites).await?;

    Ok(inertia::render(
        "Users/Edit",
        props! {
            user => json!({
                "id": user.id,
                "name": user.name,
                "email": user.email,
                "isAdmin": user.is_admin,
                "isCurrent": user.id == admin.id,
                "sites": user.sites.iter().map(|site| json!({ "siteId": site.id, "role": site.join.role })).collect::<Vec<_>>(),
            }),
            siteChoices => site_choices().await?,
        },
    ))
}

pub async fn update(
    Authenticated(admin): Authenticated<User>,
    mut user: User,
    Valid(input): Valid<UpdateUser>,
) -> laravel::Result<Redirect> {
    if user.id == admin.id && !input.is_admin {
        invalid!(is_admin => "Vous ne pouvez pas retirer votre propre rôle d'administrateur.");
    }

    db::transaction(async |_| {
        update!(user {
            name: &input.name,
            email: &input.email,
            is_admin: input.is_admin,
        })
        .await?;

        sync_sites(&user, input.is_admin, &input.sites).await
    })
    .await?;

    Ok(redirect!(index).with("status", "Les accès ont été enregistrés."))
}

pub async fn destroy(Authenticated(admin): Authenticated<User>, user: User) -> laravel::Result<Redirect> {
    admin.authorize(UserPolicy::delete, &user).await?;

    let name = user.name.clone();
    user.delete().await?;

    Ok(redirect!(index).with("status", format!("Le compte de {name} a été supprimé.")))
}

async fn sync_sites(user: &User, is_admin: bool, sites: &[SiteAccess]) -> laravel::Result<()> {
    let memberships: Vec<_> = if is_admin {
        Vec::new()
    } else {
        sites
            .iter()
            .map(|access| (access.site_id, joined!(SiteMember { role: access.role })))
            .collect()
    };

    user.sites().sync(memberships).await?;

    Ok(())
}

async fn site_choices() -> laravel::Result<Vec<Value>> {
    let sites = Site::query().order_by(Site::name).order_by(Site::id).get().await?;

    Ok(sites
        .iter()
        .map(|site| json!({ "id": site.id, "name": site.name, "domain": site.domain }))
        .collect())
}

fn summary(user: &User, current: &User) -> laravel::Result<Value> {
    let invitation_url = match user.is_invited() {
        true => Some(Invitation::url(user)?),
        false => None,
    };

    Ok(json!({
        "id": user.id,
        "name": user.name,
        "email": user.email,
        "isAdmin": user.is_admin,
        "isCurrent": user.id == current.id,
        "invitationUrl": invitation_url,
        "sites": user.sites.iter().map(|site| json!({ "id": site.id, "name": site.name, "role": site.join.role })).collect::<Vec<_>>(),
    }))
}
