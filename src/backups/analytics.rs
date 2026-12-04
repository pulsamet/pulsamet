use std::path::Path;

use pulsamet_analytics::Client;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

const CHUNK_BYTES: usize = 1024 * 1024;

pub async fn tables(client: &Client) -> laravel::Result<Vec<String>> {
    Ok(client
        .query(
            "SELECT name FROM system.tables
             WHERE database = currentDatabase() AND engine LIKE '%MergeTree'
               AND name != 'pulsamet_migrations' AND NOT endsWith(name, '_restore')
             ORDER BY name",
        )
        .fetch_all::<String>()
        .await?)
}

pub async fn migrations(client: &Client) -> laravel::Result<Vec<String>> {
    Ok(client
        .query("SELECT name FROM pulsamet_migrations ORDER BY name")
        .fetch_all::<String>()
        .await?)
}

pub async fn export(client: &Client, table: &str, file: &Path) -> laravel::Result<()> {
    let mut cursor = client
        .query(&format!("SELECT * FROM {}", identifier(table)?))
        .fetch_bytes("Native")?;
    let mut output = tokio::fs::File::create(file).await?;
    while let Some(chunk) = cursor.next().await? {
        output.write_all(&chunk).await?;
    }
    output.flush().await?;

    Ok(())
}

/// Charge la sauvegarde dans une copie vide de la table, échangée ensuite par [`swap`] : la table
/// en service reste intacte tant que tout n'est pas prêt.
pub async fn stage(client: &Client, table: &str, file: &Path) -> laravel::Result<()> {
    let table = identifier(table)?;
    client
        .query(&format!("DROP TABLE IF EXISTS {table}_restore"))
        .execute()
        .await?;
    client
        .query(&format!("CREATE TABLE {table}_restore AS {table}"))
        .execute()
        .await?;

    let mut insert = client.insert_formatted_with(format!("INSERT INTO {table}_restore FORMAT Native"));
    let mut input = tokio::fs::File::open(file).await?;
    loop {
        let mut chunk = Vec::with_capacity(CHUNK_BYTES);
        let read = (&mut input).take(CHUNK_BYTES as u64).read_to_end(&mut chunk).await?;
        if read == 0 {
            break;
        }
        insert.send(chunk.into()).await?;
    }
    insert.end().await?;

    Ok(())
}

pub async fn swap(client: &Client, table: &str) -> laravel::Result<()> {
    let table = identifier(table)?;
    client
        .query(&format!("EXCHANGE TABLES {table} AND {table}_restore"))
        .execute()
        .await?;

    discard(client, table).await
}

pub async fn discard(client: &Client, table: &str) -> laravel::Result<()> {
    let table = identifier(table)?;
    client
        .query(&format!("DROP TABLE IF EXISTS {table}_restore"))
        .execute()
        .await?;

    Ok(())
}

/// Les noms viennent du manifeste lu sur le disque : ils sont interpolés dans le SQL.
fn identifier(table: &str) -> laravel::Result<&str> {
    let valid = !table.is_empty()
        && table
            .chars()
            .all(|character| character.is_ascii_lowercase() || character.is_ascii_digit() || character == '_');
    if !valid {
        return Err(laravel::Error::msg(format!(
            "Nom de table ClickHouse invalide : {table}"
        )));
    }

    Ok(table)
}
