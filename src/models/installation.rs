use laravel::model::{Faker, IntoCreate, create, factory, model};
use laravel::time::Timestamp;

#[model]
pub struct Installation {
    pub id: i64,
    pub initialized_at: Timestamp,
}

impl Installation {
    pub async fn is_initialized() -> laravel::Result<bool> {
        Self::query().exists().await
    }
}

#[factory(Installation)]
pub struct InstallationFactory;

impl InstallationFactory {
    fn definition(_fake: &mut Faker) -> impl IntoCreate<Installation> {
        create!(Installation {
            initialized_at: laravel::now(),
        })
    }
}
