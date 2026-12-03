mod support;

use app::models::{Installation, ProcessUsage, User};
use app::monitoring;
use laravel::testing::prelude::*;
use support::TestClickhouse;

#[laravel::test]
async fn the_scheduler_records_its_own_memory_and_cpu(_app: Application) -> laravel::Result<()> {
    monitoring::record_scheduler().await?;
    monitoring::record_scheduler().await?;

    let usages = ProcessUsage::query().get().await?;
    assert_eq!(usages.len(), 1);
    assert_eq!(usages[0].process, monitoring::SCHEDULER);
    assert!(usages[0].memory_bytes > 0);

    Ok(())
}

#[laravel::test]
async fn administrators_see_what_each_part_of_pulsamet_uses(app: Application) -> laravel::Result<()> {
    Installation::factory().create().await?;
    let _clickhouse = TestClickhouse::start(&app).await;
    ProcessUsage::record(monitoring::WORKER, 64 * 1024 * 1024, 1.5).await?;
    let admin = User::factory().admin().create().await?;

    app.get("/usage")
        .acting_as(&admin)
        .await
        .assert_inertia()
        .has_count("processes", 3)
        .equals("processes.1.process", "worker")
        .equals("processes.1.memoryBytes", 64 * 1024 * 1024)
        .equals("processes.0.memoryBytes", serde_json::Value::Null)
        .equals("postgres.pendingEvents", 0)
        .equals("clickhouse.events", 0);

    let member = User::factory().create().await?;
    app.get("/usage").acting_as(&member).await.assert_status(403);

    Ok(())
}
