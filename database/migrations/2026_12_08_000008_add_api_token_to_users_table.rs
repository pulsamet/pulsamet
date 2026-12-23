use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("users", |table| {
            table.string("api_token_hash").nullable().unique();
            table.string("api_token_hint").nullable();
        })
        .await?;

    Ok(())
}
