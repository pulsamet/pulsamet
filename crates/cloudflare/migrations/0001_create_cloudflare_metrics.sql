CREATE TABLE IF NOT EXISTS cloudflare_metrics (
    site_id UInt64,
    bucket DateTime('UTC'),
    dataset LowCardinality(String),
    metric LowCardinality(String),
    dimension LowCardinality(String),
    value UInt64,
    estimated Bool,
    version UInt64
)
ENGINE = ReplacingMergeTree(version)
PARTITION BY toYYYYMM(bucket)
ORDER BY (site_id, dataset, metric, dimension, bucket)
