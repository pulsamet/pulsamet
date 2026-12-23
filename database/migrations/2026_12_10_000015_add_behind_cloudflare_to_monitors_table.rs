use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("monitors", |table| {
            table.boolean("behind_cloudflare").default(false);
        })
        .await?;

    Ok(())
}
