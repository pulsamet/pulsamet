use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("monitor_notification_channels", |table| {
            table.boolean("weekly_digest").default(false);
        })
        .await?;

    Ok(())
}
