use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("monitors", |table| {
            table.timestamp("paused_until").nullable();
            table.index(["paused_until"]);
        })
        .await?;

    Ok(())
}
