use laravel::db::{self, AnyTransaction};

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("monitor_import_batches", |table| {
            table.uuid("id").primary();
            table.foreign_id("user_id").nullable().constrained().null_on_delete();
            table.string("file_name");
            table.string("format").length(10);
            table.string("source_version").nullable();
            table.string("status").length(20);
            table.jsonb("report");
            table.jsonb("selection").default("[]");
            table.string("error").nullable();
            table.timestamp("imported_at").nullable();
            table.timestamp("rolled_back_at").nullable();
            table.timestamps();
        })
        .await?;

    tx.schema()
        .create("monitor_import_items", |table| {
            table.id();
            table.foreign_uuid("batch_id").references("monitor_import_batches").cascade_on_delete();
            table.string("source_kind").length(20);
            table.string("source_key");
            table.string("object_type").length(30).nullable();
            table.string("object_id").nullable();
            table.string("status").length(20);
            table.string("message").nullable();
            table.timestamps();
        })
        .await?;

    // Rejouer un import ne recrée pas un objet déjà importé et toujours présent.
    db::query!(
        "CREATE UNIQUE INDEX monitor_import_items_source ON monitor_import_items (source_kind, source_key) WHERE status = 'created'"
    )
    .statement()
    .await?;

    Ok(())
}
