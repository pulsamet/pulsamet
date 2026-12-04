use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("sites", |table| {
            table.drop_column("user_id");
        })
        .await
}
