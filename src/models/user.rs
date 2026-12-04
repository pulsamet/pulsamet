use laravel::auth::{Access, Authenticatable, RememberToken, policy};
use laravel::hash::PasswordHash;
use laravel::mail::Address;
use laravel::model::{BelongsToMany, Faker, IntoCreate, create, factory, model};
use laravel::time::Timestamp;

use crate::models::{Site, SiteMember, SiteRole};

#[model]
#[derive(Authenticatable)]
pub struct User {
    pub id: i64,
    pub name: String,
    pub email: String,
    pub email_verified_at: Option<Timestamp>,
    #[serde(skip)]
    pub password: PasswordHash,
    #[serde(skip)]
    pub remember_token: Option<RememberToken>,
    #[default]
    pub is_admin: bool,
    pub invited_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to_many]
    pub sites: BelongsToMany<Site, SiteMember>,
}

impl User {
    pub fn is_invited(&self) -> bool {
        self.invited_at.is_some()
    }

    pub async fn role_on(&self, site: &Site) -> laravel::Result<Option<SiteRole>> {
        Ok(self.sites().joined().find(site.id).await?.map(|site| site.join.role))
    }

    /// Sites the user can open, with whether they may change their settings.
    pub async fn visible_sites(&self) -> laravel::Result<Vec<(Site, bool)>> {
        if self.is_admin {
            let sites = Site::query().order_by(Site::name).order_by(Site::id).get().await?;

            return Ok(sites.into_iter().map(|site| (site, true)).collect());
        }

        let sites = self
            .sites()
            .joined()
            .query(|sites| sites.order_by(Site::name).order_by(Site::id))
            .get()
            .await?;

        Ok(sites
            .into_iter()
            .map(|site| {
                let can_manage = site.join.role == SiteRole::Manager;
                (site.model, can_manage)
            })
            .collect())
    }
}

impl From<&User> for Address {
    fn from(user: &User) -> Self {
        Address::new(&user.email).with_name(&user.name)
    }
}

pub struct UserPolicy;

#[policy]
impl UserPolicy {
    pub fn view_any(user: &User) -> bool {
        user.is_admin
    }

    pub fn create(user: &User) -> bool {
        user.is_admin
    }

    pub fn update(user: &User, _target: &User) -> bool {
        user.is_admin
    }

    pub fn delete(user: &User, target: &User) -> Access {
        if !user.is_admin {
            Access::deny_as_not_found()
        } else if user.id == target.id {
            Access::deny("Vous ne pouvez pas supprimer votre propre compte.")
        } else {
            Access::allow()
        }
    }
}

#[factory(User)]
pub struct UserFactory;

impl UserFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<User> {
        create!(User {
            name: fake.name(),
            email: fake.unique().email(),
            email_verified_at: laravel::now(),
            password: "password",
        })
    }

    pub fn admin(self) -> Self {
        self.state(|user, _| user.is_admin(true))
    }

    pub fn invited(self) -> Self {
        self.state(|user, _| user.invited_at(laravel::now()).email_verified_at(None::<Timestamp>))
    }

    pub fn unverified(self) -> Self {
        self.state(|user, _| user.email_verified_at(None::<Timestamp>))
    }
}
