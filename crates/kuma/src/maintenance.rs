use serde_json::Value;

use crate::datetime::{normalize_datetime, normalize_time_of_day};
use crate::error::ImportError;
use crate::model::{ImportedMaintenance, MaintenanceKind};
use crate::raw::Record;

const SAME_AS_SERVER: &str = "SAME_AS_SERVER";

pub(crate) fn convert(
    record: &Record,
    monitor_source_ids: Vec<i64>,
    server_timezone: Option<&str>,
) -> Result<ImportedMaintenance, ImportError> {
    let source_id = record
        .i64("id")
        .ok_or_else(|| ImportError::InvalidStructure("maintenance sans identifiant".into()))?;
    let strategy = record.str("strategy").unwrap_or_default();
    let kind = timezone(record, server_timezone).and_then(|timezone| match strategy.as_str() {
        "single" => once(record, timezone),
        "recurring-weekday" => weekly(record, timezone),
        "" => Err("Stratégie de maintenance absente".to_owned()),
        other => Err(format!("Stratégie « {other} » non prise en charge")),
    });
    Ok(ImportedMaintenance {
        source_id,
        title: record
            .str("title")
            .unwrap_or_else(|| format!("Maintenance {source_id}")),
        description: record.str("description"),
        active: record.bool("active").unwrap_or(true),
        strategy,
        kind,
        monitor_source_ids,
    })
}

/// Kuma accepte `SAME_AS_SERVER` : on le résout avec le fuseau du serveur s'il est connu.
fn timezone(record: &Record, server_timezone: Option<&str>) -> Result<String, String> {
    let declared = record.str("timezone").unwrap_or_else(|| SAME_AS_SERVER.to_owned());
    let resolved = if declared == SAME_AS_SERVER {
        server_timezone
            .map(str::to_owned)
            .ok_or("Fuseau « même que le serveur » sans fuseau serveur connu")?
    } else {
        declared
    };
    let plausible = !resolved.is_empty()
        && resolved
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '/' | '_' | '+' | '-'));
    if plausible {
        Ok(resolved)
    } else {
        Err("Fuseau horaire invalide".to_owned())
    }
}

fn once(record: &Record, timezone: String) -> Result<MaintenanceKind, String> {
    let date = |key: &str| {
        record
            .str(key)
            .and_then(|raw| normalize_datetime(&raw))
            .ok_or_else(|| "Dates de début et de fin absentes ou invalides".to_owned())
    };
    Ok(MaintenanceKind::Once {
        starts_at: date("startdate")?,
        ends_at: date("enddate")?,
        timezone,
    })
}

fn weekly(record: &Record, timezone: String) -> Result<MaintenanceKind, String> {
    let time = |key: &str| {
        record
            .str(key)
            .and_then(|raw| normalize_time_of_day(&raw))
            .ok_or_else(|| "Heures de début et de fin absentes ou invalides".to_owned())
    };
    Ok(MaintenanceKind::Weekly {
        weekdays: weekdays(record)?,
        start_time: time("starttime")?,
        end_time: time("endtime")?,
        timezone,
    })
}

/// Kuma numérote le dimanche 0 (ou 7) ; Pulsamet de 1 (lundi) à 7 (dimanche).
fn weekdays(record: &Record) -> Result<Vec<u8>, String> {
    const INVALID: &str = "Jours de la semaine absents ou invalides";
    let Ok(Some(Value::Array(days))) = record.json(&["weekdays"]) else {
        return Err(INVALID.to_owned());
    };
    let mut converted = days
        .iter()
        .map(|day| match day.as_i64() {
            Some(0 | 7) => Some(7),
            Some(day @ 1..=6) => u8::try_from(day).ok(),
            _ => None,
        })
        .collect::<Option<Vec<u8>>>()
        .ok_or(INVALID)?;
    converted.sort_unstable();
    converted.dedup();
    if converted.is_empty() {
        return Err(INVALID.to_owned());
    }
    Ok(converted)
}
