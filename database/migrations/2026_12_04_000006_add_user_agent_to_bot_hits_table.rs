use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("bot_hits", |table| {
            table.string("user_agent").length(512).nullable();
        })
        .await
}
