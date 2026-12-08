use serde_json::Value;

use crate::error::ImportError;
use crate::model::{KumaBackup, Limits, SourceFormat};
use crate::raw::Record;
use crate::{channel, monitor};

/// Analyse une sauvegarde JSON (« Export Backup » d'Uptime Kuma 1.x) avec les limites par défaut.
pub fn parse_json(bytes: &[u8]) -> Result<KumaBackup, ImportError> {
    parse_json_with_limits(bytes, &Limits::default())
}

/// Comme [`parse_json`], avec des limites explicites.
///
/// Les sauvegardes JSON ne contiennent ni historique, ni maintenances, ni pages de statut.
pub fn parse_json_with_limits(bytes: &[u8], limits: &Limits) -> Result<KumaBackup, ImportError> {
    let size = bytes.len() as u64;
    if size > limits.max_bytes {
        return Err(ImportError::TooLarge {
            size,
            max: limits.max_bytes,
        });
    }
    let root: Value = serde_json::from_slice(bytes).map_err(|e| ImportError::InvalidJson(e.to_string()))?;
    let Value::Object(root) = root else {
        return Err(structure("la racine doit être un objet"));
    };

    let monitor_list =
        list(root.get("monitorList"), "monitorList")?.ok_or_else(|| structure("« monitorList » absent"))?;
    if monitor_list.len() > limits.max_monitors {
        return Err(ImportError::TooManyMonitors {
            count: monitor_list.len(),
            max: limits.max_monitors,
        });
    }

    let monitor_records = records(monitor_list, "monitorList")?;
    let (monitors, groups) = monitor::convert_all(&monitor_records)?;
    let notification_list = list(root.get("notificationList"), "notificationList")?;
    let channels = records(notification_list.map_or(&[][..], Vec::as_slice), "notificationList")?
        .iter()
        .map(channel::convert)
        .collect::<Result<_, _>>()?;

    Ok(KumaBackup {
        format: SourceFormat::Json,
        version: root.get("version").and_then(Value::as_str).map(str::to_owned),
        monitors,
        groups,
        channels,
        maintenances: Vec::new(),
        status_pages: Vec::new(),
        heartbeats: Vec::new(),
        heartbeats_truncated: false,
    })
}

fn structure(message: &str) -> ImportError {
    ImportError::InvalidStructure(message.to_owned())
}

fn list<'a>(value: Option<&'a Value>, name: &str) -> Result<Option<&'a Vec<Value>>, ImportError> {
    match value {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Array(items)) => Ok(Some(items)),
        Some(_) => Err(ImportError::InvalidStructure(format!("« {name} » doit être une liste"))),
    }
}

fn records(items: &[Value], name: &str) -> Result<Vec<Record>, ImportError> {
    items
        .iter()
        .map(|item| match item {
            Value::Object(object) => Ok(Record::from_object(object)),
            _ => Err(ImportError::InvalidStructure(format!(
                "« {name} » contient un élément qui n'est pas un objet"
            ))),
        })
        .collect()
}
