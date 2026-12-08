use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("users", |table| {
            table.string("api_token_hash").nullable().unique();
            table.string("api_token_hint").nullable();
        })
        .await?;

    Ok(())
}
