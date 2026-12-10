use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("site_integrations", |table| {
            table.id();
            table.foreign_id("site_id").constrained().cascade_on_delete();
            table.string("provider").length(20);
            table.text("credentials").nullable();
            table.string("credential_hint").nullable();
            table.integer("generation").default(1);
            table.jsonb("config");
            table.jsonb("capabilities").nullable();
            table.jsonb("datasets").default("{}");
            table.string("status").length(20).default("synchronisation");
            table.timestamp("last_success_at").nullable();
            table.timestamp("next_sync_at").nullable();
            table.timestamp("lease_until").nullable();
            table.foreign_id("connected_by").nullable().references("users").null_on_delete();
            table.timestamp("connected_at");
            table.timestamp("credential_changed_at");
            table.timestamps();

            table.unique(["site_id", "provider"]);
            table.index(["status", "next_sync_at"]);
        })
        .await
}
