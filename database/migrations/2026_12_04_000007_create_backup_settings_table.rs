use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("backup_settings", |table| {
            table.id();
            table.string("frequency").default("off");
            table.string("time").length(5).default("03:00");
            table.small_integer("weekday").default(1);
            table.string("timezone").default("UTC");
            table.integer("keep").default(7);
            table.timestamp("last_scheduled_at").nullable();
            table.timestamp("last_failure_at").nullable();
            table.text("last_failure").nullable();
            table.string("last_restore_backup").nullable();
            table.timestamp("last_restore_at").nullable();
            table.text("last_restore_failure").nullable();
        })
        .await?;

    Ok(())
}
