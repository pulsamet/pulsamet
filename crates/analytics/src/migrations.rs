use crate::error::Result;
use clickhouse::Client;

const MIGRATIONS: &[(&str, &str)] = &[
    (
        "0001_create_events",
        include_str!("../migrations/0001_create_events.sql"),
    ),
    (
        "0002_add_browser_version",
        include_str!("../migrations/0002_add_browser_version.sql"),
    ),
    (
        "0003_add_from_server",
        include_str!("../migrations/0003_add_from_server.sql"),
    ),
    ("0004_add_query", include_str!("../migrations/0004_add_query.sql")),
];

const CREATE_TRACKING_TABLE: &str = "CREATE TABLE IF NOT EXISTS pulsamet_migrations (
    name String,
    applied_at DateTime
) ENGINE = MergeTree ORDER BY name";

/// Applique les migrations en attente et renvoie leurs noms.
pub async fn migrate(client: &Client) -> Result<Vec<String>> {
    client.query(CREATE_TRACKING_TABLE).execute().await?;
    let applied: Vec<String> = client.query("SELECT name FROM pulsamet_migrations").fetch_all().await?;

    let mut newly_applied = Vec::new();
    for (name, sql) in MIGRATIONS {
        if applied.iter().any(|done| done == name) {
            continue;
        }
        client.query(sql).execute().await?;
        client
            .query("INSERT INTO pulsamet_migrations (name, applied_at) SELECT {name:String}, now()")
            .param("name", name)
            .execute()
            .await?;
        newly_applied.push((*name).to_string());
    }
    Ok(newly_applied)
}
