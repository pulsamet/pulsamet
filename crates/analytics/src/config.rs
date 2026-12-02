use crate::error::{Error, Result};
use clickhouse::Client;

#[derive(Debug, Clone)]
pub struct Config {
    pub url: String,
    pub user: String,
    pub password: String,
    pub database: String,
}

pub fn client(config: &Config) -> Client {
    server_client(config).with_database(&config.database)
}

fn server_client(config: &Config) -> Client {
    Client::default()
        .with_url(&config.url)
        .with_user(&config.user)
        .with_password(&config.password)
}

pub async fn create_database(config: &Config) -> Result<()> {
    let name = quoted_database(config)?;
    server_client(config)
        .query(&format!("CREATE DATABASE IF NOT EXISTS {name}"))
        .execute()
        .await?;
    Ok(())
}

pub async fn drop_database(config: &Config) -> Result<()> {
    let name = quoted_database(config)?;
    server_client(config)
        .query(&format!("DROP DATABASE IF EXISTS {name}"))
        .execute()
        .await?;
    Ok(())
}

// Les noms de base ne peuvent pas être liés comme paramètres : liste blanche stricte.
fn quoted_database(config: &Config) -> Result<String> {
    let name = &config.database;
    let valid = !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    if valid {
        Ok(format!("`{name}`"))
    } else {
        Err(Error::InvalidDatabaseName(name.clone()))
    }
}
