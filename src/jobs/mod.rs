use laravel::container::Inject;
use laravel::queue::{Queueable, job};

use crate::services::clickhouse::Clickhouse;

#[derive(Queueable)]
pub struct DeleteSiteEvents {
    pub site_id: i64,
}

#[job]
impl DeleteSiteEvents {
    pub async fn handle(self, clickhouse: Inject<Clickhouse>) -> laravel::Result<()> {
        pulsamet_analytics::delete_site_events(clickhouse.client(), self.site_id as u64).await?;

        Ok(())
    }
}
