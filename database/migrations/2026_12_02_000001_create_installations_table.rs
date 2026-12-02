use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("installations", |table| {
            table.id();
            table.timestamp("initialized_at");
        })
        .await?;

    tx.query("CREATE UNIQUE INDEX installations_single_row ON installations ((true))")
        .statement()
        .await?;

    Ok(())
}
