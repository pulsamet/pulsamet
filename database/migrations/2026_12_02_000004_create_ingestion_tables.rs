use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("event_buffer", |table| {
            table.id();
            table.foreign_id("site_id").constrained().cascade_on_delete();
            table.uuid("event_id");
            table.big_integer("visitor_key");
            table.string("country").length(2).default("");
            table.jsonb("payload");
            table.timestamp("occurred_at");
            table.timestamp("flushed_at").nullable();

            table.unique(["site_id", "event_id"]);
            table.index(["flushed_at", "id"]);
        })
        .await?;

    tx.schema()
        .create("visitor_salts", |table| {
            table.date("day").primary();
            table.binary("salt");
        })
        .await?;

    tx.schema()
        .create("visitor_states", |table| {
            table.foreign_id("site_id").constrained().cascade_on_delete();
            table.big_integer("visitor_key");
            table.uuid("visit_id");
            table.timestamp("last_seen_at").index();
            table.string("referrer_domain").default("");
            table.string("utm_source").default("");
            table.string("utm_medium").default("");
            table.string("utm_campaign").default("");
            table.string("utm_term").default("");
            table.string("utm_content").default("");

            table.primary(["site_id", "visitor_key"]);
        })
        .await
}
