use laravel::model::model;
use laravel::str::Uuid;
use laravel::time::Timestamp;

#[model(table = "monitor_import_batches")]
pub struct ImportBatch {
    #[key]
    pub id: Uuid,
    pub user_id: Option<i64>,
    pub file_name: String,
    pub format: String,
    pub source_version: Option<String>,
    pub status: String,
    pub report: serde_json::Value,
    pub selection: serde_json::Value,
    pub error: Option<String>,
    pub imported_at: Option<Timestamp>,
    pub rolled_back_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model(table = "monitor_import_items")]
pub struct ImportItem {
    pub id: i64,
    pub batch_id: Uuid,
    pub source_kind: String,
    pub source_key: String,
    pub object_type: Option<String>,
    pub object_id: Option<String>,
    pub status: String,
    pub message: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
