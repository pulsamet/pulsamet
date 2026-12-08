use std::collections::HashMap;
use std::io::Read;
use std::path::Path;

use serde_json::Value;
use sqlx::sqlite::SqliteConnectOptions;
use sqlx::{AssertSqlSafe, Connection, Row, SqliteConnection};

use crate::datetime::normalize_datetime;
use crate::error::ImportError;
use crate::model::{ImportedHeartbeat, ImportedMaintenance, ImportedStatusPage, KumaBackup, Limits, SourceFormat};
use crate::raw::Record;
use crate::{SQLITE_HEADER, channel, maintenance, monitor};

const MONITOR_COLUMNS: &[&str] = &[
    "id",
    "name",
    "type",
    "active",
    "parent",
    "interval",
    "retry_interval",
    "maxretries",
    "timeout",
    "resend_interval",
    "url",
    "method",
    "headers",
    "body",
    "http_body_encoding",
    "auth_method",
    "basic_auth_user",
    "basic_auth_pass",
    "accepted_statuscodes_json",
    "maxredirects",
    "ignore_tls",
    "expiry_notification",
    "upside_down",
    "proxy_id",
    "keyword",
    "invert_keyword",
    "json_path",
    "json_path_operator",
    "expected_value",
    "hostname",
    "port",
    "dns_resolve_type",
    "dns_resolve_server",
    "conditions",
];
const NOTIFICATION_COLUMNS: &[&str] = &["id", "name", "config", "active"];
const MAINTENANCE_COLUMNS: &[&str] = &[
    "id",
    "title",
    "description",
    "active",
    "strategy",
    "start_date",
    "end_date",
    "start_time",
    "end_time",
    "weekdays",
    "timezone",
];
const STATUS_PAGE_COLUMNS: &[&str] = &["id", "slug", "title", "description", "published", "password"];
const GROUP_COLUMNS: &[&str] = &["id", "name", "status_page_id", "weight"];
const HEARTBEAT_COLUMNS: &[&str] = &["monitor_id", "status", "time", "ping", "important"];

/// Lit un instantané `kuma.db` (Kuma 1.23 ou 2.0) avec les limites par défaut.
pub async fn read_sqlite(path: &Path) -> Result<KumaBackup, ImportError> {
    read_sqlite_with_limits(path, &Limits::default()).await
}

/// Comme [`read_sqlite`], avec des limites explicites.
///
/// La base est ouverte en lecture seule et `immutable` : un `-wal` éventuel est ignoré,
/// il faut donc fournir un instantané cohérent. Seuls nos propres `SELECT` sont exécutés.
pub async fn read_sqlite_with_limits(path: &Path, limits: &Limits) -> Result<KumaBackup, ImportError> {
    check_file(path, limits)?;
    let options = SqliteConnectOptions::new()
        .filename(path)
        .read_only(true)
        .immutable(true);
    let mut conn = SqliteConnection::connect_with(&options).await?;
    let backup = read_all(&mut conn, limits).await;
    let _ = conn.close().await;
    backup
}

fn check_file(path: &Path, limits: &Limits) -> Result<(), ImportError> {
    let mut file = std::fs::File::open(path)?;
    let size = file.metadata()?.len();
    if size > limits.max_bytes {
        return Err(ImportError::TooLarge {
            size,
            max: limits.max_bytes,
        });
    }
    let mut header = [0u8; SQLITE_HEADER.len()];
    let is_sqlite = file.read_exact(&mut header).is_ok() && header == *SQLITE_HEADER;
    if is_sqlite { Ok(()) } else { Err(ImportError::NotSqlite) }
}

async fn read_all(conn: &mut SqliteConnection, limits: &Limits) -> Result<KumaBackup, ImportError> {
    let settings = settings(conn).await?;
    let monitor_records = monitors(conn, limits).await?;
    let (monitors, groups) = monitor::convert_all(&monitor_records)?;
    let (heartbeats, heartbeats_truncated) = heartbeats(conn, limits).await?;

    Ok(KumaBackup {
        format: SourceFormat::Sqlite,
        version: settings.get("version").cloned(),
        monitors,
        groups,
        channels: channels(conn).await?,
        maintenances: maintenances(conn, settings.get("serverTimezone").map(String::as_str)).await?,
        status_pages: status_pages(conn).await?,
        heartbeats,
        heartbeats_truncated,
    })
}

async fn table_columns(conn: &mut SqliteConnection, table: &str) -> Result<Vec<String>, ImportError> {
    let sql = format!("PRAGMA table_info(\"{table}\")");
    let rows = sqlx::query(AssertSqlSafe(sql)).fetch_all(&mut *conn).await?;
    rows.iter()
        .map(|row| row.try_get::<String, _>("name").map_err(Into::into))
        .collect()
}

/// Lit `table` en ne sélectionnant que les colonnes de `wanted` réellement présentes dans
/// cette version du schéma. `None` si la table (ou toutes ces colonnes) est absente.
/// Les noms viennent de constantes, jamais du fichier analysé.
async fn select(
    conn: &mut SqliteConnection,
    table: &str,
    wanted: &[&str],
    tail: &str,
) -> Result<Option<Vec<Record>>, ImportError> {
    let present = table_columns(conn, table).await?;
    let columns: Vec<&str> = wanted
        .iter()
        .copied()
        .filter(|column| present.iter().any(|p| p == column))
        .collect();
    if columns.is_empty() {
        return Ok(None);
    }
    let list = columns
        .iter()
        .enumerate()
        .map(|(i, column)| format!("CAST(\"{column}\" AS TEXT) AS v{i}"))
        .collect::<Vec<_>>()
        .join(", ");
    let sql = format!("SELECT {list} FROM \"{table}\" {tail}");
    let rows = sqlx::query(AssertSqlSafe(sql)).fetch_all(&mut *conn).await?;

    rows.iter()
        .map(|row| {
            let mut record = Record::default();
            for (i, column) in columns.iter().enumerate() {
                if let Some(text) = row.try_get::<Option<String>, _>(i)? {
                    record.insert(column, Value::String(text));
                }
            }
            Ok(record)
        })
        .collect::<Result<Vec<_>, ImportError>>()
        .map(Some)
}

async fn settings(conn: &mut SqliteConnection) -> Result<HashMap<String, String>, ImportError> {
    let tail = "WHERE \"key\" IN ('version', 'serverTimezone')";
    let rows = select(conn, "setting", &["key", "value"], tail).await?;
    Ok(rows
        .into_iter()
        .flatten()
        .filter_map(|row| Some((row.str("key")?, unquote(&row.str("value")?))))
        .collect())
}

/// Kuma enregistre certaines valeurs sous forme de chaîne JSON (`"Europe/Paris"` avec guillemets).
fn unquote(value: &str) -> String {
    serde_json::from_str::<String>(value).unwrap_or_else(|_| value.to_owned())
}

fn id_pairs(rows: Option<Vec<Record>>, left: &str, right: &str) -> HashMap<i64, Vec<i64>> {
    let mut map: HashMap<i64, Vec<i64>> = HashMap::new();
    for row in rows.into_iter().flatten() {
        if let (Some(key), Some(value)) = (row.i64(left), row.i64(right)) {
            map.entry(key).or_default().push(value);
        }
    }
    map
}

async fn monitors(conn: &mut SqliteConnection, limits: &Limits) -> Result<Vec<Record>, ImportError> {
    if table_columns(conn, "monitor").await?.is_empty() {
        return Err(ImportError::MissingTable("monitor"));
    }
    let count: i64 = sqlx::query_scalar(AssertSqlSafe("SELECT COUNT(*) FROM \"monitor\"".to_owned()))
        .fetch_one(&mut *conn)
        .await?;
    let count = usize::try_from(count).unwrap_or(usize::MAX);
    if count > limits.max_monitors {
        return Err(ImportError::TooManyMonitors {
            count,
            max: limits.max_monitors,
        });
    }

    let mut records = select(conn, "monitor", MONITOR_COLUMNS, "")
        .await?
        .ok_or(ImportError::MissingTable("monitor"))?;
    let links = select(conn, "monitor_notification", &["monitor_id", "notification_id"], "").await?;
    let mut notifications = id_pairs(links, "monitorid", "notificationid");
    for record in &mut records {
        let ids = record.i64("id").and_then(|id| notifications.remove(&id));
        let list: serde_json::Map<String, Value> = ids
            .into_iter()
            .flatten()
            .map(|id| (id.to_string(), Value::Bool(true)))
            .collect();
        record.insert("notificationIDList", Value::Object(list));
    }
    Ok(records)
}

async fn channels(conn: &mut SqliteConnection) -> Result<Vec<crate::ImportedChannel>, ImportError> {
    select(conn, "notification", NOTIFICATION_COLUMNS, "")
        .await?
        .into_iter()
        .flatten()
        .map(|record| channel::convert(&record))
        .collect()
}

async fn maintenances(
    conn: &mut SqliteConnection,
    server_timezone: Option<&str>,
) -> Result<Vec<ImportedMaintenance>, ImportError> {
    let links = select(conn, "monitor_maintenance", &["maintenance_id", "monitor_id"], "").await?;
    let mut monitors = id_pairs(links, "maintenanceid", "monitorid");
    select(conn, "maintenance", MAINTENANCE_COLUMNS, "")
        .await?
        .into_iter()
        .flatten()
        .map(|record| {
            let ids = record.i64("id").and_then(|id| monitors.remove(&id)).unwrap_or_default();
            maintenance::convert(&record, ids, server_timezone)
        })
        .collect()
}

async fn status_pages(conn: &mut SqliteConnection) -> Result<Vec<ImportedStatusPage>, ImportError> {
    let pages = select(conn, "status_page", STATUS_PAGE_COLUMNS, "")
        .await?
        .unwrap_or_default();
    let mut groups = select(conn, "group", GROUP_COLUMNS, "WHERE \"status_page_id\" IS NOT NULL")
        .await?
        .unwrap_or_default();
    groups.sort_by_key(|group| (group.i64("weight").unwrap_or(0), group.i64("id")));
    let links = select(conn, "monitor_group", &["group_id", "monitor_id", "weight"], "").await?;
    let mut monitors_by_group = ordered_monitors_by_group(links);

    pages
        .iter()
        .map(|page| {
            let source_id = page
                .i64("id")
                .ok_or_else(|| ImportError::InvalidStructure("page de statut sans identifiant".into()))?;
            let page_groups = groups
                .iter()
                .filter(|group| group.i64("statuspageid") == Some(source_id))
                .filter_map(|group| {
                    let id = group.i64("id")?;
                    Some((group.str("name")?, monitors_by_group.remove(&id).unwrap_or_default()))
                })
                .collect();
            Ok(status_page(page, source_id, page_groups))
        })
        .collect()
}

fn ordered_monitors_by_group(links: Option<Vec<Record>>) -> HashMap<i64, Vec<i64>> {
    let mut rows: Vec<(i64, i64, i64)> = links
        .into_iter()
        .flatten()
        .filter_map(|row| {
            Some((
                row.i64("groupid")?,
                row.i64("weight").unwrap_or(0),
                row.i64("monitorid")?,
            ))
        })
        .collect();
    rows.sort_unstable_by_key(|(group, weight, monitor)| (*group, *weight, *monitor));
    let mut map: HashMap<i64, Vec<i64>> = HashMap::new();
    for (group, _, monitor) in rows {
        map.entry(group).or_default().push(monitor);
    }
    map
}

fn status_page(page: &Record, source_id: i64, groups: Vec<(String, Vec<i64>)>) -> ImportedStatusPage {
    let mut warnings = Vec::new();
    if page.str("password").is_some() {
        warnings.push("Page protégée par mot de passe dans Kuma : le mot de passe n'est pas importé".to_owned());
    }
    let slug = page.str("slug").unwrap_or_else(|| format!("page-{source_id}"));
    ImportedStatusPage {
        source_id,
        title: page.str("title").unwrap_or_else(|| slug.clone()),
        slug,
        description: page.str("description"),
        published: page.bool("published").unwrap_or(true),
        groups,
        warnings,
    }
}

/// Les `limits.max_heartbeats` battements les plus récents, en ordre chronologique.
/// Les lignes dont le statut ou la date sont hors format sont écartées. Le message est ignoré.
async fn heartbeats(
    conn: &mut SqliteConnection,
    limits: &Limits,
) -> Result<(Vec<ImportedHeartbeat>, bool), ImportError> {
    if limits.max_heartbeats == 0 {
        return Ok((Vec::new(), false));
    }
    let tail = format!(
        "WHERE \"status\" BETWEEN 0 AND 3 ORDER BY \"time\" DESC LIMIT {}",
        limits.max_heartbeats.saturating_add(1)
    );
    let rows = select(conn, "heartbeat", HEARTBEAT_COLUMNS, &tail)
        .await?
        .unwrap_or_default();
    let truncated = rows.len() > limits.max_heartbeats;
    let mut heartbeats: Vec<_> = rows.iter().take(limits.max_heartbeats).filter_map(heartbeat).collect();
    heartbeats.reverse();
    Ok((heartbeats, truncated))
}

fn heartbeat(row: &Record) -> Option<ImportedHeartbeat> {
    let time = row.str("time")?;
    normalize_datetime(&time)?;
    Some(ImportedHeartbeat {
        monitor_source_id: row.i64("monitorid")?,
        time,
        status: u8::try_from(row.i64("status")?).ok().filter(|s| *s <= 3)?,
        ping_ms: row
            .f64("ping")
            .filter(|ping| *ping >= 0.0)
            .map(|ping| ping.round() as u32),
        important: row.bool("important").unwrap_or(false),
    })
}
