use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("monitor_maintenance_windows", |table| {
            table.id();
            table.string("title");
            table.text("reason").nullable();
            table.string("kind").length(10);
            table.string("timezone").default("UTC");
            table.date_time("starts_at").nullable();
            table.date_time("ends_at").nullable();
            table.jsonb("weekdays").default("[]");
            table.string("start_time").length(5).nullable();
            table.string("end_time").length(5).nullable();
            table.boolean("active").default(true);
            table.foreign_uuid("import_batch_id").nullable();
            table.timestamps();
        })
        .await?;

    tx.schema()
        .create("monitor_maintenance_targets", |table| {
            table.foreign_id("maintenance_window_id").references("monitor_maintenance_windows").cascade_on_delete();
            table.foreign_uuid("monitor_id").constrained().cascade_on_delete();

            table.primary(["maintenance_window_id", "monitor_id"]);
        })
        .await?;

    Ok(())
}
