#![allow(dead_code)]

use std::sync::Arc;

use app::models::{Installation, Site, SiteMember, SiteRole, User};
use app::services::clickhouse::Clickhouse;
use laravel::model::{create, joined};
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use pulsamet_analytics::Config;
use pulsamet_cloudflare::MetricRow;

pub const FIREFOX: &str = "Mozilla/5.0 (X11; Linux x86_64; rv:121.0) Gecko/20100101 Firefox/121.0";

/// A throwaway ClickHouse database swapped into the container, dropped when the test ends.
pub struct TestClickhouse {
    pub service: Arc<Clickhouse>,
}

impl TestClickhouse {
    pub async fn start(app: &Application) -> Self {
        let config = Config {
            url: env_or("CLICKHOUSE_URL", "http://127.0.0.1:8123"),
            user: env_or("CLICKHOUSE_USER", "pulsamet"),
            password: env_or("CLICKHOUSE_PASSWORD", "password"),
            database: format!("pulsamet_test_{}", laravel::str::uuid().simple()),
        };
        pulsamet_analytics::create_database(&config).await.unwrap();
        let service = app.swap(Clickhouse::new(config));
        pulsamet_analytics::migrate(service.client()).await.unwrap();
        pulsamet_monitoring::store::migrate(service.client()).await.unwrap();
        pulsamet_cloudflare::migrate(service.client()).await.unwrap();

        Self { service }
    }

    pub async fn count(&self, condition: &str) -> u64 {
        self.service
            .client()
            .query(&format!("SELECT count() FROM events FINAL WHERE {condition}"))
            .fetch_one::<u64>()
            .await
            .unwrap()
    }
}

impl Drop for TestClickhouse {
    fn drop(&mut self) {
        let config = self.service.config().clone();
        std::thread::spawn(move || {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap();
            runtime.block_on(pulsamet_analytics::drop_database(&config)).ok();
        })
        .join()
        .ok();
    }
}

fn env_or(name: &str, default: &str) -> String {
    std::env::var(name).unwrap_or_else(|_| default.to_owned())
}

pub async fn site() -> laravel::Result<Site> {
    Installation::factory().create().await?;
    let site = Site::factory().create().await?;
    member(&site, SiteRole::Manager).await?;

    create!(site.domains() { domain: "*.example.org" }).await?;

    Ok(site)
}

/// A new user who may open the site with the given role.
pub async fn member(site: &Site, role: SiteRole) -> laravel::Result<User> {
    let user = User::factory().create().await?;
    site.members().attach((&user, joined!(SiteMember { role }))).await?;

    Ok(user)
}

pub fn at(value: &str) -> Timestamp {
    value.parse().unwrap()
}

pub fn cloudflare_row(
    when: &str,
    dataset: &'static str,
    metric: &'static str,
    dimension: &str,
    value: u64,
) -> MetricRow {
    MetricRow {
        bucket: at(when).as_second(),
        dataset,
        metric,
        dimension: dimension.to_owned(),
        value,
        estimated: false,
    }
}

pub fn pageview(site: &Site, url: &str) -> String {
    pageview_from(site, url, None)
}

pub fn pageview_from(site: &Site, url: &str, referrer: Option<&str>) -> String {
    json!({
        "site": site.public_id,
        "id": laravel::str::uuid(),
        "type": "pageview",
        "url": url,
        "ref": referrer,
        "w": 1440,
    })
    .to_string()
}

pub fn page_url(site: &Site, path: &str) -> String {
    format!("https://{}{path}", site.domain)
}
