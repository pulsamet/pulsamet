use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("monitor_notification_channels", |table| {
            table.boolean("weekly_digest").default(false);
        })
        .await?;

    Ok(())
}
