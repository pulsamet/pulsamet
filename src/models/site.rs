use laravel::auth::{Access, policy};
use laravel::db::Json;
use laravel::model::{BelongsToMany, Faker, HasMany, IntoCreate, create, factory, join_row, model};
use laravel::prelude::*;
use laravel::str;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

use crate::models::{SiteDomain, User};

#[model]
pub struct Site {
    pub id: i64,
    pub name: String,
    pub domain: String,
    pub public_id: String,
    #[default]
    pub timezone: String,
    #[default]
    pub excluded_paths: Json<Vec<String>>,
    #[default]
    pub engagement_events: Json<Vec<String>>,
    pub last_event_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to_many]
    pub members: BelongsToMany<User, SiteMember>,
    #[has_many]
    pub domains: HasMany<SiteDomain>,
}

impl Site {
    pub fn new_public_id() -> String {
        str::random(10).to_lowercase()
    }

    pub async fn allowed_hosts(&self) -> laravel::Result<Vec<String>> {
        let additional = self
            .domains()
            .order_by(SiteDomain::domain)
            .pluck(SiteDomain::domain)
            .await?;

        Ok(std::iter::once(self.domain.clone()).chain(additional).collect())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum SiteRole {
    Manager,
    Viewer,
}

#[join_row(table = "site_user")]
pub struct SiteMember {
    pub role: SiteRole,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

pub struct SitePolicy;

#[policy]
impl SitePolicy {
    fn before(user: &User) -> Option<bool> {
        user.is_admin.then_some(true)
    }

    pub fn create(_user: &User) -> bool {
        false
    }

    pub async fn view(user: &User, site: &Site) -> laravel::Result<Access> {
        Ok(match user.role_on(site).await? {
            Some(_) => Access::allow(),
            None => Access::deny_as_not_found(),
        })
    }

    pub async fn update(user: &User, site: &Site) -> laravel::Result<Access> {
        Ok(match user.role_on(site).await? {
            Some(SiteRole::Manager) => Access::allow(),
            Some(SiteRole::Viewer) => Access::deny("Vous pouvez consulter ce site, mais pas le modifier."),
            None => Access::deny_as_not_found(),
        })
    }

    pub async fn delete(user: &User, site: &Site) -> laravel::Result<Access> {
        Ok(match user.role_on(site).await? {
            Some(_) => Access::deny("Seul un administrateur peut supprimer un site."),
            None => Access::deny_as_not_found(),
        })
    }
}

#[factory(Site)]
pub struct SiteFactory;

impl SiteFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<Site> {
        create!(Site {
            name: fake.company(),
            domain: format!("{}.example.test", fake.alphanumeric(10).to_lowercase()),
            public_id: Site::new_public_id(),
        })
    }
}
