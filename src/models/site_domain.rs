use laravel::model::{BelongsTo, Faker, IntoCreate, create, factory, model};

use crate::models::Site;

#[model]
pub struct SiteDomain {
    pub id: i64,
    pub site_id: i64,
    pub domain: String,

    #[belongs_to]
    pub site: BelongsTo<Site>,
}

#[factory(SiteDomain)]
pub struct SiteDomainFactory;

impl SiteDomainFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<SiteDomain> {
        create!(SiteDomain {
            site: Site::factory(),
            domain: format!("{}.example.test", fake.alphanumeric(10).to_lowercase()),
        })
    }
}
