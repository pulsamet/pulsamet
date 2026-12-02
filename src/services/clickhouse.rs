use laravel::config::Section;
use laravel::container::singleton;
use pulsamet_analytics::{Client, Config};

use crate::config::pulsamet::Pulsamet;

pub struct Clickhouse {
    config: Config,
    client: Client,
}

impl Clickhouse {
    pub fn new(config: Config) -> Self {
        let client = pulsamet_analytics::client(&config);

        Self { config, client }
    }

    pub fn client(&self) -> &Client {
        &self.client
    }

    pub fn config(&self) -> &Config {
        &self.config
    }
}

#[singleton]
async fn clickhouse(settings: Section<Pulsamet>) -> laravel::Result<Clickhouse> {
    Ok(Clickhouse::new(Config {
        url: settings.clickhouse_url.clone(),
        user: settings.clickhouse_user.clone(),
        password: settings.clickhouse_password.clone(),
        database: settings.clickhouse_database.clone(),
    }))
}
