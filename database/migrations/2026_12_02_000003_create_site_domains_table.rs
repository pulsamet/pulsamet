use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("site_domains", |table| {
            table.id();
            table.foreign_id("site_id").constrained().cascade_on_delete();
            table.string("domain");

            table.unique(["site_id", "domain"]);
        })
        .await
}
