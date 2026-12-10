use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("site_alerts", |table| {
            table.id();
            table.foreign_id("site_id").constrained().cascade_on_delete();
            table.string("kind").length(30);
            table.timestamp("opened_at");
            table.timestamp("resolved_at").nullable();
            table.jsonb("details").default("{}");
            table.timestamps();

            table.index(["site_id", "kind"]);
        })
        .await?;

    tx.query("CREATE UNIQUE INDEX site_alerts_one_open_per_kind ON site_alerts (site_id, kind) WHERE resolved_at IS NULL")
        .statement()
        .await?;

    Ok(())
}
