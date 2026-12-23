use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("bot_hits", |table| {
            table.string("user_agent").length(512).nullable();
        })
        .await
}
