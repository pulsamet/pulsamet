use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("monitors", |table| {
            table.string("heartbeat_token").length(64).nullable().unique();
            table.integer("heartbeat_grace_seconds").default(300);
            table.timestamp("last_heartbeat_at").nullable();
        })
        .await?;

    Ok(())
}
