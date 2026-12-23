use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("bot_hits", |table| {
            table.string("ip").length(45).nullable();
        })
        .await
}
