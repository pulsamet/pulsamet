use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("monitors", |table| {
            table.integer("slow_threshold_ms").nullable();
            table.integer("slow_streak").default(0);
            table.boolean("slow_reported").default(false);
            table.integer("last_status_code").nullable();
            table.string("last_error_detail").length(200).nullable();
        })
        .await?;

    Ok(())
}
