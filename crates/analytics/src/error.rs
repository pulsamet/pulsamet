#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("clickhouse error: {0}")]
    ClickHouse(#[from] clickhouse::error::Error),
    #[error("invalid time zone: {0:?}")]
    InvalidTimezone(String),
    #[error("invalid database name: {0:?}")]
    InvalidDatabaseName(String),
    #[error("invalid date range: from is after to")]
    InvalidRange,
}

pub type Result<T, E = Error> = std::result::Result<T, E>;
