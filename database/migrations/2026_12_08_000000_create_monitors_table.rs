use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("monitors", |table| {
            table.uuid("id").primary();
            table.foreign_id("site_id").nullable().constrained().null_on_delete();
            table.string("name");
            table.string("type").length(10);
            table.string("target_host").nullable();
            table.integer("target_port").nullable();
            table.text("url").nullable();
            table.string("method").length(10).nullable();
            table.string("content_match_mode").length(10).nullable();
            table.text("content_match_text").nullable();
            table.jsonb("http").nullable();
            table.jsonb("dns").nullable();
            table.string("auth_mode").length(20).default("none");
            table.text("secrets").nullable();
            table.integer("interval_seconds").default(60);
            table.integer("timeout_ms").default(10_000);
            table.small_integer("max_retries").default(2);
            table.integer("retry_interval_seconds").default(15);
            table.boolean("enabled").default(true);
            table.string("state").length(10).default("unknown");
            table.timestamp("next_check_at").nullable();
            table.timestamp("last_check_at").nullable();
            table.integer("last_latency_ms").nullable();
            table.string("last_error_category").length(40).nullable();
            table.integer("failure_count").default(0);
            table.timestamp("first_failure_at").nullable();
            table.integer("config_version").default(1);
            table.string("registered_domain").nullable();
            table.boolean("domain_check_enabled").default(true);
            table.jsonb("domain_thresholds").default("[30,15,7,3,1]");
            table.foreign_uuid("import_batch_id").nullable();
            table.timestamps();

            table.index(["enabled", "next_check_at"]);
            table.index("registered_domain");
        })
        .await?;

    Ok(())
}
