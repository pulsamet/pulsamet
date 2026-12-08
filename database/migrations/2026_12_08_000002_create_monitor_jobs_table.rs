use laravel::db::{self, AnyTransaction};

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("monitor_jobs", |table| {
            table.uuid("id").primary();
            table.foreign_uuid("monitor_id").constrained().cascade_on_delete();
            table.string("kind").length(10);
            table.timestamp("scheduled_at");
            table.integer("config_version");
            table.integer("attempt").default(1);
            table.string("status").length(10).default("pending");
            table.timestamp("lease_until").nullable();
            table.jsonb("result").nullable();
            table.boolean("in_maintenance").default(false);
            table.timestamp("started_at").nullable();
            table.timestamp("finished_at").nullable();
            table.timestamp("exported_at").nullable();
            table.foreign_id("user_id").nullable().constrained().null_on_delete();
            table.timestamps();

            table.unique(["monitor_id", "kind", "scheduled_at"]);
            table.index(["status", "scheduled_at"]);
        })
        .await?;

    db::query!("CREATE INDEX monitor_jobs_unexported ON monitor_jobs (finished_at) WHERE exported_at IS NULL AND status = 'done'")
        .statement()
        .await?;

    Ok(())
}
