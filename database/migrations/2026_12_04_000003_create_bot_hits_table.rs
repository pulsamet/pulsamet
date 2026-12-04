use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("bot_hits", |table| {
            table.id();
            table.foreign_id("site_id").constrained().cascade_on_delete();
            table.string("bot");
            table.text("path");
            table.timestamp("occurred_at");

            table.index(["site_id", "occurred_at"]);
        })
        .await
}
