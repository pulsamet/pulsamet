CREATE TABLE IF NOT EXISTS monitor_checks (
    check_id UUID,
    monitor_id UUID,
    site_id UInt64,
    scheduled_at DateTime64(3, 'UTC'),
    checked_at DateTime64(3, 'UTC'),
    kind LowCardinality(String),
    outcome LowCardinality(String),
    monitor_type LowCardinality(String),
    config_version UInt32,
    status_code Nullable(UInt16),
    latency_ms Nullable(UInt32),
    total_duration_ms Nullable(UInt32),
    content_match Nullable(Bool),
    assertion_passed Nullable(Bool),
    error_category LowCardinality(String),
    detail String,
    dns_records Array(String),
    in_maintenance Bool,
    origin LowCardinality(String),
    probe_id LowCardinality(String),
    inserted_at DateTime64(3, 'UTC') DEFAULT now64(3)
)
ENGINE = ReplacingMergeTree(inserted_at)
PARTITION BY toYYYYMM(checked_at)
ORDER BY (monitor_id, toDate(checked_at), check_id)
