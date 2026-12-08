use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("monitor_tls_states", |table| {
            table.id();
            table.foreign_uuid("monitor_id").unique().constrained().cascade_on_delete();
            table.timestamp("checked_at");
            table.timestamp("expires_at").nullable();
            table.string("state").length(20);
            table.jsonb("notified_thresholds").default("[]");
            table.timestamps();
        })
        .await?;

    tx.schema()
        .create("monitor_domain_states", |table| {
            table.id();
            table.string("domain").unique();
            table.string("source").nullable();
            table.timestamp("checked_at").nullable();
            table.timestamp("expires_at").nullable();
            table.timestamp("last_reliable_expires_at").nullable();
            table.timestamp("last_reliable_at").nullable();
            table.string("state").length(20).default("unknown");
            table.string("last_error").nullable();
            table.timestamp("next_check_at");
            table.jsonb("notified_thresholds").default("[]");
            table.timestamps();
        })
        .await?;

    Ok(())
}
