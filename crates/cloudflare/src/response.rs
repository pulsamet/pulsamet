//! Conversion des réponses GraphQL en lignes de métriques.
//!
//! Une métrique sans ligne est absente, jamais zéro. Les codes HTTP sont regroupés en classes
//! (`5xx` inclut les `52x`) avec le détail des codes 520 à 527 en plus.

use std::collections::BTreeMap;

use serde_json::Value;

use crate::capabilities::{SecurityMode, TimeDimension};
use crate::error::{Failure, classify_graphql_error};
use crate::fields;
use crate::query::{Alias, floor_to, parse_rfc3339};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MetricRow {
    /// Début du créneau, secondes Unix.
    pub bucket: i64,
    pub dataset: &'static str,
    pub metric: &'static str,
    pub dimension: String,
    pub value: u64,
    pub estimated: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Parsed {
    pub rows: Vec<MetricRow>,
    pub failed: Vec<(Alias, Failure)>,
}

impl Parsed {
    pub fn is_complete(&self) -> bool {
        self.failed.is_empty()
    }

    pub fn failure(&self, alias: Alias) -> Option<&Failure> {
        self.failed
            .iter()
            .find(|(failed, _)| *failed == alias)
            .map(|(_, failure)| failure)
    }
}

type Nodes<'a> = (BTreeMap<&'static str, &'a Vec<Value>>, Vec<(Alias, Failure)>);

/// Lit les nœuds demandés. Les erreurs d'un nœud (`path`) ne touchent pas les autres ; une erreur
/// sans nœud identifiable les atteint tous.
fn nodes<'a>(body: &'a Value, requested: &[Alias]) -> Nodes<'a> {
    let zone = &body["data"]["viewer"]["zones"][0];
    let mut failed: Vec<(Alias, Failure)> = Vec::new();

    for error in body["errors"].as_array().into_iter().flatten() {
        let failure = classify_graphql_error(error);
        let paths: Vec<Alias> = error["path"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|step| step.as_str().and_then(Alias::from_name))
            .collect();
        let targets = if paths.is_empty() { requested.to_vec() } else { paths };
        for alias in targets {
            if requested.contains(&alias) && !failed.iter().any(|(known, _)| *known == alias) {
                failed.push((alias, failure.clone()));
            }
        }
    }

    let mut found = BTreeMap::new();
    for alias in requested {
        if failed.iter().any(|(known, _)| known == alias) {
            continue;
        }
        match zone[alias.name()].as_array() {
            Some(rows) => {
                found.insert(alias.name(), rows);
            }
            None => failed.push((
                *alias,
                if zone.is_null() {
                    Failure::NoAccess
                } else {
                    Failure::Invalid("Réponse de Cloudflare incomplète.".to_owned())
                },
            )),
        }
    }

    (found, failed)
}

#[derive(Default)]
struct Totals(BTreeMap<(i64, &'static str, &'static str, String), u64>);

impl Totals {
    fn add(&mut self, bucket: i64, dataset: &'static str, metric: &'static str, dimension: String, value: u64) {
        *self.0.entry((bucket, dataset, metric, dimension)).or_default() += value;
    }

    fn rows(self, estimated: bool) -> Vec<MetricRow> {
        self.0
            .into_iter()
            .map(|((bucket, dataset, metric, dimension), value)| MetricRow {
                bucket,
                dataset,
                metric,
                dimension,
                value,
                estimated,
            })
            .collect()
    }
}

fn number(value: &Value) -> u64 {
    value
        .as_u64()
        .or_else(|| value.as_f64().map(|float| float.max(0.0) as u64))
        .unwrap_or(0)
}

fn bucket(dimensions: &Value, field: &str) -> Option<i64> {
    parse_rfc3339(dimensions[field].as_str()?)
}

/// Les datasets adaptatifs sont échantillonnés quand le volume est fort : leurs lignes sont des estimations.
pub fn parse_http(body: &Value, requested: &[Alias], time: TimeDimension) -> Parsed {
    let (found, failed) = nodes(body, requested);
    let mut totals = Totals::default();

    for (name, rows) in found {
        for row in rows {
            let dimensions = &row["dimensions"];
            let count = number(&row["count"]);
            match name {
                "requests" => {
                    let Some(at) = bucket(dimensions, time.field()) else {
                        continue;
                    };
                    totals.add(at, "http", "requests", String::new(), count);
                    totals.add(at, "http", "bytes", String::new(), number(&row["sum"][fields::BYTES]));
                    if row["sum"].get(fields::VISITS).is_some() {
                        totals.add(at, "http", "visits", String::new(), number(&row["sum"][fields::VISITS]));
                    }
                }
                "cache" => {
                    let Some(at) = bucket(dimensions, time.field()) else {
                        continue;
                    };
                    let status = dimensions[fields::CACHE_STATUS]
                        .as_str()
                        .unwrap_or_default()
                        .to_lowercase();
                    let status = if status.is_empty() {
                        "unknown".to_owned()
                    } else {
                        status
                    };
                    totals.add(at, "http", "cache", status, count);
                }
                "status" => {
                    let Some(at) = bucket(dimensions, time.field()) else {
                        continue;
                    };
                    let code = number(&dimensions[fields::EDGE_STATUS]);
                    if !(100..600).contains(&code) {
                        continue;
                    }
                    totals.add(at, "http", "status", format!("{}xx", code / 100), count);
                    if (520..=527).contains(&code) {
                        totals.add(at, "http", "status", code.to_string(), count);
                    }
                }
                "latency" => {
                    let Some(at) = bucket(dimensions, time.field()) else {
                        continue;
                    };
                    let quantiles = &row["quantiles"];
                    if count == 0 || !quantiles[fields::ORIGIN_P50].is_number() {
                        continue;
                    }
                    totals.add(
                        at,
                        "http",
                        "origin_p50",
                        String::new(),
                        number(&quantiles[fields::ORIGIN_P50]),
                    );
                    totals.add(
                        at,
                        "http",
                        "origin_p95",
                        String::new(),
                        number(&quantiles[fields::ORIGIN_P95]),
                    );
                    totals.add(at, "http", "origin_requests", String::new(), count);
                }
                "country" => {
                    let Some(at) = bucket(dimensions, fields::HOUR) else {
                        continue;
                    };
                    let country = dimensions[fields::COUNTRY].as_str().unwrap_or_default().to_uppercase();
                    let country = if country.is_empty() { "XX".to_owned() } else { country };
                    totals.add(at, "http", "country", country, count);
                }
                _ => {}
            }
        }
    }

    Parsed {
        rows: totals.rows(true),
        failed,
    }
}

/// Résultat de la lecture des événements de sécurité d'une fenêtre.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SecurityParsed {
    pub parsed: Parsed,
    /// Événements bruts : la page est pleine, des événements ont pu être manqués.
    pub truncated: bool,
}

/// `mode` vient de la requête envoyée. Les événements bruts sont comptés en mémoire par action et
/// par créneau de 5 minutes, puis oubliés : seul le décompte est conservé.
pub fn parse_security(body: &Value, mode: SecurityMode, limit: usize) -> SecurityParsed {
    let (found, failed) = nodes(body, &[Alias::Security]);
    let mut totals = Totals::default();
    let mut truncated = false;

    if let Some(rows) = found.get(Alias::Security.name()) {
        match mode {
            SecurityMode::Groups(time) => {
                for row in rows.iter() {
                    let dimensions = &row["dimensions"];
                    let Some(at) = bucket(dimensions, time.field()) else {
                        continue;
                    };
                    let action = dimensions[fields::ACTION].as_str().unwrap_or_default().to_lowercase();
                    totals.add(
                        at,
                        "security",
                        "action",
                        action_or_unknown(action),
                        number(&row["count"]),
                    );
                }
            }
            SecurityMode::Raw => {
                truncated = rows.len() >= limit;
                for row in rows.iter() {
                    let Some(at) = row["datetime"].as_str().and_then(parse_rfc3339) else {
                        continue;
                    };
                    let action = row[fields::ACTION].as_str().unwrap_or_default().to_lowercase();
                    totals.add(floor_to(at, 300), "security", "action", action_or_unknown(action), 1);
                }
            }
            SecurityMode::Unavailable => {}
        }
    }

    SecurityParsed {
        parsed: Parsed {
            rows: totals.rows(mode != SecurityMode::Raw || truncated),
            failed,
        },
        truncated,
    }
}

fn action_or_unknown(action: String) -> String {
    if action.is_empty() {
        "unknown".to_owned()
    } else {
        action
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn zone(nodes: Value) -> Value {
        json!({ "data": { "viewer": { "zones": [nodes] } }, "errors": null })
    }

    fn find<'a>(parsed: &'a Parsed, metric: &str, dimension: &str) -> Vec<&'a MetricRow> {
        parsed
            .rows
            .iter()
            .filter(|row| row.metric == metric && row.dimension == dimension)
            .collect()
    }

    #[test]
    fn http_rows_are_grouped_into_classes_with_the_52x_detail() {
        let body = zone(json!({
            "requests": [{
                "count": 120,
                "sum": { "edgeResponseBytes": 4096, "visits": 30 },
                "dimensions": { "datetimeFiveMinutes": "2026-12-10T10:05:00Z" },
            }],
            "status": [
                { "count": 100, "dimensions": { "datetimeFiveMinutes": "2026-12-10T10:05:00Z", "edgeResponseStatus": 200 } },
                { "count": 5, "dimensions": { "datetimeFiveMinutes": "2026-12-10T10:05:00Z", "edgeResponseStatus": 521 } },
                { "count": 3, "dimensions": { "datetimeFiveMinutes": "2026-12-10T10:05:00Z", "edgeResponseStatus": 503 } },
            ],
            "cache": [
                { "count": 70, "dimensions": { "datetimeFiveMinutes": "2026-12-10T10:05:00Z", "cacheStatus": "HIT" } },
            ],
            "country": [
                { "count": 90, "dimensions": { "datetimeHour": "2026-12-10T10:00:00Z", "clientCountryName": "fr" } },
            ],
            "latency": [
                { "count": 40, "quantiles": { "originResponseDurationMsP50": 180.4, "originResponseDurationMsP95": 920 }, "dimensions": { "datetimeFiveMinutes": "2026-12-10T10:05:00Z" } },
            ],
        }));
        let requested = [
            Alias::Requests,
            Alias::Status,
            Alias::Cache,
            Alias::Country,
            Alias::Latency,
        ];

        let parsed = parse_http(&body, &requested, TimeDimension::FiveMinutes);

        assert!(parsed.is_complete());
        assert_eq!(find(&parsed, "requests", "")[0].value, 120);
        assert_eq!(find(&parsed, "bytes", "")[0].value, 4096);
        assert_eq!(find(&parsed, "visits", "")[0].value, 30);
        assert_eq!(find(&parsed, "status", "5xx")[0].value, 8);
        assert_eq!(find(&parsed, "status", "521")[0].value, 5);
        assert!(find(&parsed, "status", "503").is_empty());
        assert_eq!(find(&parsed, "cache", "hit")[0].value, 70);
        assert_eq!(find(&parsed, "country", "FR")[0].bucket, 1_796_896_800);
        assert_eq!(find(&parsed, "origin_p50", "")[0].value, 180);
        assert_eq!(find(&parsed, "origin_p95", "")[0].value, 920);
        assert_eq!(find(&parsed, "origin_requests", "")[0].value, 40);
        assert!(parsed.rows.iter().all(|row| row.estimated));
    }

    #[test]
    fn an_error_on_one_node_leaves_the_others_intact() {
        let mut body = zone(json!({
            "requests": [{ "count": 1, "sum": { "edgeResponseBytes": 1 }, "dimensions": { "datetimeFiveMinutes": "2026-12-10T10:05:00Z" } }],
            "cache": null,
        }));
        body["errors"] = json!([{
            "message": "zone 'z' does not have access to the path",
            "path": ["viewer", "zones", 0, "cache"],
        }]);

        let parsed = parse_http(&body, &[Alias::Requests, Alias::Cache], TimeDimension::FiveMinutes);

        assert_eq!(parsed.failure(Alias::Cache), Some(&Failure::NoAccess));
        assert!(parsed.failure(Alias::Requests).is_none());
        assert_eq!(find(&parsed, "requests", "").len(), 1);
    }

    #[test]
    fn an_error_without_a_path_reaches_every_node() {
        let mut body = zone(json!(null));
        body["errors"] = json!([{ "message": "unable to authenticate request" }]);

        let parsed = parse_http(&body, &[Alias::Requests, Alias::Cache], TimeDimension::FiveMinutes);

        assert_eq!(parsed.failed.len(), 2);
        assert!(
            parsed
                .failed
                .iter()
                .all(|(_, failure)| *failure == Failure::Unauthorized)
        );
    }

    #[test]
    fn raw_security_events_are_counted_by_action_and_five_minute_bucket() {
        let event = |action: &str, at: &str| json!({ "action": action, "datetime": at });
        let body = zone(json!({
            "security": [
                event("block", "2026-12-10T10:01:10Z"),
                event("block", "2026-12-10T10:04:59Z"),
                event("challenge", "2026-12-10T10:06:00Z"),
            ],
        }));

        let result = parse_security(&body, SecurityMode::Raw, 10);

        assert!(!result.truncated);
        assert_eq!(find(&result.parsed, "action", "block")[0].value, 2);
        assert_eq!(
            find(&result.parsed, "action", "challenge")[0].bucket - find(&result.parsed, "action", "block")[0].bucket,
            300
        );
        assert!(result.parsed.rows.iter().all(|row| !row.estimated));
    }

    #[test]
    fn a_full_raw_page_is_flagged_truncated_and_estimated() {
        let events: Vec<Value> = (0..3)
            .map(|_| json!({ "action": "block", "datetime": "2026-12-10T10:01:10Z" }))
            .collect();

        let result = parse_security(&zone(json!({ "security": events })), SecurityMode::Raw, 3);

        assert!(result.truncated);
        assert!(result.parsed.rows.iter().all(|row| row.estimated));
    }
}
