use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("status_pages", |table| {
            table.id();
            table.string("slug").unique();
            table.string("title");
            table.text("description").nullable();
            table.string("logo_url").nullable();
            table.boolean("published").default(false);
            table.foreign_uuid("import_batch_id").nullable();
            table.timestamps();
        })
        .await?;

    tx.schema()
        .create("status_page_monitors", |table| {
            table.foreign_id("status_page_id").constrained().cascade_on_delete();
            table.foreign_uuid("monitor_id").constrained().cascade_on_delete();
            table.string("group_name").default("");
            table.string("display_name").nullable();
            table.integer("position").default(0);

            table.primary(["status_page_id", "monitor_id"]);
        })
        .await?;

    tx.schema()
        .create("status_announcements", |table| {
            table.id();
            table.foreign_id("status_page_id").constrained().cascade_on_delete();
            table.string("title");
            table.text("body");
            table.string("kind").length(20).default("info");
            table.timestamp("published_at");
            table.timestamp("ended_at").nullable();
            table.timestamps();
        })
        .await?;

    Ok(())
}
