use laravel::db::{self, AnyTransaction};

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("site_user", |table| {
            table.foreign_id("site_id").constrained().cascade_on_delete();
            table.foreign_id("user_id").constrained().cascade_on_delete();
            table.string("role").length(20);
            table.timestamps();

            table.unique(["site_id", "user_id"]);
        })
        .await?;

    db::query!(
        "INSERT INTO site_user (site_id, user_id, role, created_at, updated_at)
        SELECT id, user_id, 'manager', CURRENT_TIMESTAMP, CURRENT_TIMESTAMP FROM sites"
    )
    .insert()
    .await?;

    Ok(())
}
