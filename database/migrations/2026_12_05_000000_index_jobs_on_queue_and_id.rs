use laravel::db::AnyTransaction;

/// Depuis Laravel for Rust 0.2, `queue::tables!()` crée directement l'index `(queue, id)` : seules
/// les bases créées avant gardent l'ancien index sur `queue` seul, plus lent pour la file ordonnée.
pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    if !tx.schema().has_index("jobs", "jobs_queue_index").await? {
        return Ok(());
    }

    tx.schema()
        .alter("jobs", |table| {
            table.drop_index("jobs_queue_index");
            table.index(["queue", "id"]);
        })
        .await
}
