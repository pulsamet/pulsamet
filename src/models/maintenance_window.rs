use laravel::db::Json;
use laravel::model::model;
use laravel::str::Uuid;
use laravel::time::{Timestamp, civil::DateTime};

/// Fenêtre ponctuelle (`once`, dates locales) ou hebdomadaire (`weekly`, jours et heures locaux).
#[model(table = "monitor_maintenance_windows")]
pub struct MaintenanceWindow {
    pub id: i64,
    pub title: String,
    pub reason: Option<String>,
    pub kind: String,
    pub timezone: String,
    pub starts_at: Option<DateTime>,
    pub ends_at: Option<DateTime>,
    /// 1 = lundi … 7 = dimanche.
    pub weekdays: Json<Vec<i8>>,
    pub start_time: Option<String>,
    pub end_time: Option<String>,
    pub active: bool,
    pub import_batch_id: Option<Uuid>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
