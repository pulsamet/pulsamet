use laravel::model::{model, row};
use laravel::time::Timestamp;

#[model]
pub struct ProcessUsage {
    pub id: i64,
    pub process: String,
    pub memory_bytes: i64,
    pub cpu_percent: f64,
    pub recorded_at: Timestamp,
}

impl ProcessUsage {
    pub async fn record(process: &str, memory_bytes: u64, cpu_percent: f32) -> laravel::Result<()> {
        let rows = row!([ProcessUsage {
            process: process.to_owned(),
            memory_bytes: memory_bytes.cast_signed(),
            cpu_percent: f64::from(cpu_percent),
            recorded_at: laravel::now(),
        }]);

        ProcessUsage::upsert(
            rows,
            [ProcessUsage::process],
            (
                ProcessUsage::memory_bytes,
                ProcessUsage::cpu_percent,
                ProcessUsage::recorded_at,
            ),
        )
        .await?;

        Ok(())
    }
}
