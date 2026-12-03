use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("process_usages", |table| {
            table.id();
            table.string("process").unique();
            table.big_integer("memory_bytes");
            table.double("cpu_percent");
            table.timestamp("recorded_at");
        })
        .await?;

    Ok(())
}
