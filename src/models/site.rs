use laravel::auth::{Access, policy};
use laravel::db::Json;
use laravel::model::{BelongsTo, Faker, HasMany, IntoCreate, create, factory, model};
use laravel::str;
use laravel::time::Timestamp;

use crate::models::{SiteDomain, User};

#[model]
pub struct Site {
    pub id: i64,
    pub user_id: i64,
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

    #[belongs_to]
    pub user: BelongsTo<User>,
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

pub struct SitePolicy;

#[policy]
impl SitePolicy {
    pub fn view(user: &User, site: &Site) -> Access {
        Self::owned_by(user, site)
    }

    pub fn update(user: &User, site: &Site) -> Access {
        Self::owned_by(user, site)
    }

    pub fn delete(user: &User, site: &Site) -> Access {
        Self::owned_by(user, site)
    }
}

impl SitePolicy {
    fn owned_by(user: &User, site: &Site) -> Access {
        if user.id == site.user_id {
            Access::allow()
        } else {
            Access::deny_as_not_found()
        }
    }
}

#[factory(Site)]
pub struct SiteFactory;

impl SiteFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<Site> {
        create!(Site {
            user: User::factory(),
            name: fake.company(),
            domain: format!("{}.example.test", fake.alphanumeric(10).to_lowercase()),
            public_id: Site::new_public_id(),
        })
    }
}
