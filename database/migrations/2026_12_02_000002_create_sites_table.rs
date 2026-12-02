use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("sites", |table| {
            table.id();
            table.foreign_id("user_id").constrained().cascade_on_delete();
            table.string("name");
            table.string("domain");
            table.string("public_id").length(10).unique();
            table.string("timezone").default("UTC");
            table.jsonb("excluded_paths").default("[]");
            table.jsonb("engagement_events").default("[]");
            table.timestamp("last_event_at").nullable();
            table.timestamps();
        })
        .await
}
