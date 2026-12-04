use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("bot_hits", |table| {
            table.string("ip").length(45).nullable();
        })
        .await
}
