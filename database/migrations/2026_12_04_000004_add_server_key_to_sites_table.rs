use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("sites", |table| {
            table.string("server_key_hash").nullable().unique();
            table.string("server_key_hint").nullable();
        })
        .await
}
