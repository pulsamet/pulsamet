use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("monitors", |table| {
            table.boolean("behind_cloudflare").default(false);
        })
        .await?;

    Ok(())
}
