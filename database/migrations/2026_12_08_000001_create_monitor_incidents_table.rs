use laravel::db::{self, AnyTransaction};

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("monitor_incidents", |table| {
            table.uuid("id").primary();
            table.foreign_uuid("monitor_id").constrained().cascade_on_delete();
            table.timestamp("first_failure_at");
            table.timestamp("confirmed_at");
            table.timestamp("ended_at").nullable();
            table.string("end_reason").length(20).nullable();
            table.string("error_category").length(40);
            table.integer("status_code").nullable();
            table.string("detail").nullable();
            table.integer("attempts").default(1);
            table.boolean("down_notified").default(false);
            table.boolean("imported").default(false);
            table.timestamps();

            table.index(["monitor_id", "first_failure_at"]);
        })
        .await?;

    // Un seul incident ouvert par moniteur, même si deux résultats concurrents le confirment.
    db::query!("CREATE UNIQUE INDEX monitor_incidents_one_open ON monitor_incidents (monitor_id) WHERE ended_at IS NULL")
        .statement()
        .await?;

    Ok(())
}
