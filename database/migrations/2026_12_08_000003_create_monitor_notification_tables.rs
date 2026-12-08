use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("monitor_notification_channels", |table| {
            table.id();
            table.string("name");
            table.string("type").length(20);
            table.text("settings");
            table.string("hint").nullable();
            table.boolean("enabled").default(true);
            table.boolean("is_default").default(false);
            table.foreign_uuid("import_batch_id").nullable();
            table.timestamps();
        })
        .await?;

    tx.schema()
        .create("monitor_channels", |table| {
            table.foreign_uuid("monitor_id").constrained().cascade_on_delete();
            table.foreign_id("channel_id").references("monitor_notification_channels").cascade_on_delete();

            table.primary(["monitor_id", "channel_id"]);
        })
        .await?;

    tx.schema()
        .create("monitor_notification_outbox", |table| {
            table.id();
            table.uuid("event_id");
            table.string("idempotency_key").unique();
            table.foreign_uuid("monitor_id").nullable().constrained().cascade_on_delete();
            table.foreign_uuid("incident_id").nullable().references("monitor_incidents").null_on_delete();
            table.foreign_id("channel_id").references("monitor_notification_channels").cascade_on_delete();
            table.string("event_type").length(30);
            table.jsonb("payload");
            table.string("status").length(10).default("pending");
            table.integer("attempts").default(0);
            table.timestamp("next_attempt_at");
            table.string("last_error").nullable();
            table.timestamp("sent_at").nullable();
            table.timestamps();

            table.index(["status", "next_attempt_at"]);
        })
        .await?;

    Ok(())
}
