//! Requêtes GraphQL en lecture seule, assemblées à partir de fragments fixes.
//!
//! Seuls les fragments dont tous les champs figurent dans `availableFields` sont inclus : un champ
//! inconnu ferait échouer toute la requête. Les hostnames viennent de `HostScope`, qui n'accepte
//! que des noms sûrs ; les dates sont fabriquées ici à partir d'entiers. Aucune saisie brute.

use serde_json::{Value, json};
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

use crate::capabilities::{Capabilities, SETTINGS_QUERY, SecurityMode, TimeDimension};
use crate::fields;
use crate::hosts::HostScope;

pub const GRAPHQL_URL: &str = "https://api.cloudflare.com/client/v4/graphql";
pub const ZONES_URL: &str = "https://api.cloudflare.com/client/v4/zones";

const MAX_PAGE: i64 = 10_000;

#[derive(Debug, Clone, PartialEq)]
pub struct Request {
    pub query: String,
    pub variables: Value,
}

/// Intervalle `[start, end[` en secondes Unix.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Window {
    pub start: i64,
    pub end: i64,
}

impl Window {
    pub fn seconds(self) -> i64 {
        self.end - self.start
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Dataset {
    Http,
    Security,
}

impl Dataset {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Http => "http",
            Self::Security => "security",
        }
    }
}

/// Un nœud de la requête, avec la métrique qu'il alimente.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Alias {
    Requests,
    Cache,
    Status,
    Country,
    Latency,
    Security,
}

impl Alias {
    pub fn name(self) -> &'static str {
        match self {
            Self::Requests => "requests",
            Self::Cache => "cache",
            Self::Status => "status",
            Self::Country => "country",
            Self::Latency => "latency",
            Self::Security => "security",
        }
    }

    pub fn dataset(self) -> Dataset {
        match self {
            Self::Security => Dataset::Security,
            _ => Dataset::Http,
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        [
            Self::Requests,
            Self::Cache,
            Self::Status,
            Self::Country,
            Self::Latency,
            Self::Security,
        ]
        .into_iter()
        .find(|alias| alias.name() == name)
    }
}

pub fn settings_request(zone_id: &str) -> Request {
    Request {
        query: SETTINGS_QUERY.to_owned(),
        variables: json!({ "zoneTag": zone_id }),
    }
}

/// Date RFC 3339 en UTC d'un instant Unix.
pub fn rfc3339(seconds: i64) -> String {
    OffsetDateTime::from_unix_timestamp(seconds)
        .ok()
        .and_then(|at| at.format(&Rfc3339).ok())
        .unwrap_or_default()
}

pub fn parse_rfc3339(value: &str) -> Option<i64> {
    OffsetDateTime::parse(value, &Rfc3339)
        .ok()
        .map(OffsetDateTime::unix_timestamp)
}

pub fn floor_to(seconds: i64, step: i64) -> i64 {
    seconds.div_euclid(step) * step
}

pub fn ceil_to(seconds: i64, step: i64) -> i64 {
    floor_to(seconds + step - 1, step)
}

#[derive(Debug, Clone, PartialEq)]
pub struct HttpQuery {
    pub request: Request,
    pub aliases: Vec<Alias>,
    pub time: TimeDimension,
}

/// Trafic HTTP de la fenêtre. `skip` écarte des nœuds déjà refusés par la zone.
/// `None` si le dataset n'est pas lisible ou si plus rien ne reste à demander.
pub fn http_request(
    zone_id: &str,
    capabilities: &Capabilities,
    scope: &HostScope,
    window: Window,
    skip: &[Alias],
) -> Option<HttpQuery> {
    let (settings, time) = capabilities.http()?;
    let host = scope.filter()?;
    let limit = page_limit(settings.max_page_size);
    let source = format!("{{{}: \"eyeball\"}}", fields::SOURCE);
    let dimension = time.field();
    let filter = |start: &str| format!("{{AND: [{{datetime_geq: {start}}}, {{datetime_lt: $end}}, {source}, {host}]}}");

    let mut nodes = Vec::new();
    let mut aliases = Vec::new();
    let mut wanted = |alias: Alias, required: &[&str]| {
        if !skip.contains(&alias) && required.iter().all(|field| settings.has(field)) {
            aliases.push(alias);
            true
        } else {
            false
        }
    };

    if wanted(Alias::Requests, &[]) {
        let visits = if settings.has(fields::VISITS) {
            format!(" {}", fields::VISITS)
        } else {
            String::new()
        };
        nodes.push(format!(
            "requests: {dataset}(limit: {limit}, filter: {filter}) {{ count sum {{ {bytes}{visits} }} dimensions {{ {dimension} }} }}",
            dataset = fields::HTTP_DATASET,
            filter = filter("$start"),
            bytes = fields::BYTES,
        ));
    }
    if wanted(Alias::Cache, &[fields::CACHE_STATUS]) {
        nodes.push(format!(
            "cache: {dataset}(limit: {limit}, filter: {filter}) {{ count dimensions {{ {dimension} {cache} }} }}",
            dataset = fields::HTTP_DATASET,
            filter = filter("$start"),
            cache = fields::CACHE_STATUS,
        ));
    }
    if wanted(Alias::Status, &[fields::EDGE_STATUS]) {
        nodes.push(format!(
            "status: {dataset}(limit: {limit}, filter: {filter}) {{ count dimensions {{ {dimension} {status} }} }}",
            dataset = fields::HTTP_DATASET,
            filter = filter("$start"),
            status = fields::EDGE_STATUS,
        ));
    }
    let hourly = wanted(Alias::Country, &[fields::COUNTRY, fields::HOUR]);
    if hourly {
        nodes.push(format!(
            "country: {dataset}(limit: {limit}, filter: {filter}) {{ count dimensions {{ {hour} {country} }} }}",
            dataset = fields::HTTP_DATASET,
            filter = filter("$hourStart"),
            hour = fields::HOUR,
            country = fields::COUNTRY,
        ));
    }
    if wanted(
        Alias::Latency,
        &[fields::ORIGIN_P50, fields::ORIGIN_P95, fields::CACHE_STATUS],
    ) {
        let statuses = fields::ORIGIN_CACHE_STATUSES
            .iter()
            .map(|status| format!("\"{status}\""))
            .collect::<Vec<_>>()
            .join(", ");
        nodes.push(format!(
            "latency: {dataset}(limit: {limit}, filter: {{AND: [{{datetime_geq: $start}}, {{datetime_lt: $end}}, {source}, {host}, {{{cache}_in: [{statuses}]}}]}}) {{ count quantiles {{ {p50} {p95} }} dimensions {{ {dimension} }} }}",
            dataset = fields::HTTP_DATASET,
            cache = fields::CACHE_STATUS,
            p50 = fields::ORIGIN_P50,
            p95 = fields::ORIGIN_P95,
        ));
    }
    if nodes.is_empty() {
        return None;
    }

    let mut declarations = vec!["$zoneTag: string!", "$start: Time!", "$end: Time!"];
    if hourly {
        declarations.push("$hourStart: Time!");
    }
    let mut variables = json!({
        "zoneTag": zone_id,
        "start": rfc3339(window.start),
        "end": rfc3339(window.end),
    });
    if hourly {
        variables["hourStart"] = json!(rfc3339(floor_to(window.start, 3600)));
    }

    Some(HttpQuery {
        request: Request {
            query: zone_query("Http", &declarations, &nodes),
            variables,
        },
        aliases,
        time,
    })
}

#[derive(Debug, Clone, PartialEq)]
pub struct SecurityQuery {
    pub request: Request,
    pub mode: SecurityMode,
    /// Taille de page demandée : une réponse pleine peut être tronquée.
    pub limit: usize,
}

/// Événements de sécurité de la fenêtre : agrégés par Cloudflare, ou bruts en forfait Free.
/// Seuls `action` et `datetime` sont demandés : jamais d'IP, de chemin ni d'user-agent.
pub fn security_request(
    zone_id: &str,
    capabilities: &Capabilities,
    scope: &HostScope,
    window: Window,
) -> Option<SecurityQuery> {
    let host = scope.filter()?;
    let mode = capabilities.security();
    let filter = format!("{{AND: [{{datetime_geq: $start}}, {{datetime_lt: $end}}, {host}]}}");

    let (node, limit) = match mode {
        SecurityMode::Groups(time) => {
            let limit = page_limit(capabilities.firewall_groups.as_ref()?.max_page_size);
            (
                format!(
                    "security: {dataset}(limit: {limit}, filter: {filter}) {{ count dimensions {{ {dimension} {action} }} }}",
                    dataset = fields::FIREWALL_GROUPS_DATASET,
                    dimension = time.field(),
                    action = fields::ACTION,
                ),
                limit,
            )
        }
        SecurityMode::Raw => {
            let limit = page_limit(capabilities.firewall_events.as_ref()?.max_page_size);
            (
                format!(
                    "security: {dataset}(limit: {limit}, filter: {filter}) {{ {action} datetime }}",
                    dataset = fields::FIREWALL_EVENTS_DATASET,
                    action = fields::ACTION,
                ),
                limit,
            )
        }
        SecurityMode::Unavailable => return None,
    };

    Some(SecurityQuery {
        request: Request {
            query: zone_query(
                "Security",
                &["$zoneTag: string!", "$start: Time!", "$end: Time!"],
                &[node],
            ),
            variables: json!({
                "zoneTag": zone_id,
                "start": rfc3339(window.start),
                "end": rfc3339(window.end),
            }),
        },
        mode,
        limit: limit as usize,
    })
}

fn page_limit(max_page_size: i64) -> i64 {
    if max_page_size <= 0 {
        MAX_PAGE
    } else {
        max_page_size.min(MAX_PAGE)
    }
}

fn zone_query(name: &str, declarations: &[&str], nodes: &[String]) -> String {
    format!(
        "query {name}({}) {{ viewer {{ zones(filter: {{zoneTag: $zoneTag}}) {{ {} }} }} }}",
        declarations.join(", "),
        nodes.join(" ")
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::capabilities::DatasetSettings;

    fn dataset(fields: &[&str]) -> DatasetSettings {
        DatasetSettings {
            enabled: true,
            available_fields: fields.iter().map(|field| (*field).to_owned()).collect(),
            max_duration: 86_400,
            not_older_than: 2_678_400,
            max_page_size: 10_000,
        }
    }

    fn capabilities() -> Capabilities {
        Capabilities {
            http: Some(dataset(&[
                "count",
                "dimensions_clientRequestHTTPHost",
                "dimensions_requestSource",
                "dimensions_datetimeFiveMinutes",
                "dimensions_datetimeHour",
                "dimensions_cacheStatus",
                "dimensions_edgeResponseStatus",
                "dimensions_clientCountryName",
                "sum_edgeResponseBytes",
                "sum_visits",
                "quantiles_originResponseDurationMsP50",
                "quantiles_originResponseDurationMsP95",
            ])),
            firewall_events: Some(dataset(&["clientRequestHTTPHost", "action", "datetime"])),
            firewall_groups: Some(dataset(&[
                "count",
                "dimensions_clientRequestHTTPHost",
                "dimensions_action",
                "dimensions_datetimeFiveMinutes",
            ])),
        }
    }

    fn scope() -> HostScope {
        HostScope::new("aipix.fr", &["hinai.aipix.fr".to_owned()], &[])
    }

    const WINDOW: Window = Window {
        start: 1_800_000_000,
        end: 1_800_003_600,
    };

    #[test]
    fn the_http_query_is_a_read_only_query_with_every_available_node() {
        let query = http_request("zone", &capabilities(), &scope(), WINDOW, &[]).unwrap();

        assert!(query.request.query.starts_with("query Http("));
        assert!(!query.request.query.contains("mutation"));
        assert_eq!(
            query.aliases,
            [
                Alias::Requests,
                Alias::Cache,
                Alias::Status,
                Alias::Country,
                Alias::Latency
            ]
        );
        assert!(query.request.query.contains("sum { edgeResponseBytes visits }"));
        assert!(
            query
                .request
                .query
                .contains("cacheStatus_in: [\"dynamic\", \"miss\", \"expired\", \"bypass\", \"revalidated\"]")
        );
        assert!(
            query
                .request
                .query
                .contains("quantiles { originResponseDurationMsP50 originResponseDurationMsP95 }")
        );
        assert!(query.request.query.contains("requestSource: \"eyeball\""));
        assert!(
            query
                .request
                .query
                .contains("clientRequestHTTPHost_in: [\"hinai.aipix.fr\", \"www.hinai.aipix.fr\"]")
        );
        assert_eq!(query.request.variables["zoneTag"], "zone");
        assert_eq!(query.request.variables["start"], "2027-01-15T08:00:00Z");
        assert_eq!(query.request.variables["hourStart"], "2027-01-15T08:00:00Z");
    }

    #[test]
    fn a_node_whose_field_is_unknown_is_left_out() {
        let mut capabilities = capabilities();
        capabilities
            .http
            .as_mut()
            .unwrap()
            .available_fields
            .retain(|field| field != "dimensions_cacheStatus");

        let query = http_request("zone", &capabilities, &scope(), WINDOW, &[Alias::Country]).unwrap();

        assert_eq!(query.aliases, [Alias::Requests, Alias::Status]);
        assert!(!query.request.query.contains("cacheStatus"));
        assert!(!query.request.query.contains("hourStart"));
    }

    #[test]
    fn latency_is_left_out_when_the_zone_has_no_origin_quantiles() {
        let mut capabilities = capabilities();
        capabilities
            .http
            .as_mut()
            .unwrap()
            .available_fields
            .retain(|field| !field.starts_with("quantiles_"));

        let query = http_request("zone", &capabilities, &scope(), WINDOW, &[]).unwrap();

        assert!(!query.aliases.contains(&Alias::Latency));
        assert!(!query.request.query.contains("originResponseDuration"));
    }

    #[test]
    fn visits_are_not_queried_when_the_zone_does_not_expose_them() {
        let mut capabilities = capabilities();
        capabilities
            .http
            .as_mut()
            .unwrap()
            .available_fields
            .retain(|field| field != "sum_visits");

        let query = http_request("zone", &capabilities, &scope(), WINDOW, &[]).unwrap();

        assert!(query.request.query.contains("sum { edgeResponseBytes }"));
        assert!(!query.request.query.contains("visits"));
    }

    #[test]
    fn the_country_window_starts_on_the_hour() {
        let window = Window {
            start: 1_800_001_500,
            end: 1_800_003_600,
        };

        let query = http_request("zone", &capabilities(), &scope(), window, &[]).unwrap();

        assert_eq!(query.request.variables["start"], "2027-01-15T08:25:00Z");
        assert_eq!(query.request.variables["hourStart"], "2027-01-15T08:00:00Z");
    }

    #[test]
    fn security_asks_only_for_the_action_and_the_date() {
        let groups = security_request("zone", &capabilities(), &scope(), WINDOW).unwrap();
        let mut free = capabilities();
        free.firewall_groups = None;
        let raw = security_request("zone", &free, &scope(), WINDOW).unwrap();

        assert_eq!(groups.mode, SecurityMode::Groups(TimeDimension::FiveMinutes));
        assert!(groups.request.query.contains("firewallEventsAdaptiveGroups"));
        assert_eq!(raw.mode, SecurityMode::Raw);
        assert!(raw.request.query.contains("{ action datetime }"));
        for query in [groups, raw] {
            for forbidden in ["clientIP", "clientRequestPath", "userAgent", "clientAsn"] {
                assert!(!query.request.query.contains(forbidden));
            }
        }
    }

    #[test]
    fn rfc3339_round_trips() {
        assert_eq!(parse_rfc3339(&rfc3339(WINDOW.start)), Some(WINDOW.start));
    }

    #[test]
    fn rounding_goes_down_or_up_to_the_step() {
        assert_eq!(floor_to(1_800_001_500, 3600), 1_800_000_000);
        assert_eq!(ceil_to(1_800_001_500, 3600), 1_800_003_600);
        assert_eq!(ceil_to(1_800_003_600, 3600), 1_800_003_600);
    }
}
