use std::net::{IpAddr, SocketAddr};

use pulsamet_monitoring::{
    AssertionOperator, Auth, ContentMatch, ContentMode, DnsTarget, HttpTarget, JsonAssertion, Method, RecordType,
    Target,
};
use serde_json::Value;

use crate::error::ImportError;
use crate::model::{ImportedGroup, ImportedMonitor};
use crate::raw::Record;

const DEFAULT_INTERVAL: u32 = 60;
const MAX_REDIRECTS: i64 = 10;
const DEFAULT_DNS_PORT: u16 = 53;
const SENSITIVE_HEADER_HINTS: [&str; 6] = ["auth", "cookie", "token", "secret", "key", "password"];

pub(crate) enum Converted {
    Monitor(Box<ImportedMonitor>),
    Group(ImportedGroup),
}

#[derive(Default)]
struct Findings {
    reasons: Vec<String>,
    warnings: Vec<String>,
    secrets: Vec<String>,
}

#[derive(Clone, Copy, PartialEq)]
enum HttpKind {
    Plain,
    Keyword,
    JsonQuery,
}

pub(crate) fn convert_all(records: &[Record]) -> Result<(Vec<ImportedMonitor>, Vec<ImportedGroup>), ImportError> {
    let mut monitors = Vec::new();
    let mut groups = Vec::new();
    for record in records {
        match convert(record)? {
            Converted::Monitor(monitor) => monitors.push(*monitor),
            Converted::Group(group) => groups.push(group),
        }
    }
    Ok((monitors, groups))
}

pub(crate) fn convert(record: &Record) -> Result<Converted, ImportError> {
    let source_id = record
        .i64("id")
        .ok_or_else(|| ImportError::InvalidStructure("moniteur sans identifiant".into()))?;
    let name = record.str("name").unwrap_or_else(|| format!("Moniteur {source_id}"));
    let kuma_type = record.str("type").unwrap_or_default().to_lowercase();
    let parent = record.i64("parent");

    if kuma_type == "group" {
        return Ok(Converted::Group(ImportedGroup {
            source_id,
            name,
            parent_source_id: parent,
        }));
    }

    let interval = positive_u32(record.i64("interval")).unwrap_or(DEFAULT_INTERVAL);
    let mut findings = Findings::default();
    let target = build_target(record, &kuma_type, &mut findings);
    if record.bool("upsidedown") == Some(true) {
        findings
            .reasons
            .push("Mode inversé (upside down) non pris en charge".into());
    }
    common_warnings(record, &mut findings);

    Ok(Converted::Monitor(Box::new(ImportedMonitor {
        source_id,
        name,
        active: record.bool("active").unwrap_or(true),
        group_source_id: parent,
        interval_seconds: interval,
        retry_interval_seconds: positive_u32(record.i64("retryinterval")).unwrap_or(interval),
        max_retries: record
            .i64("maxretries")
            .map_or(0, |n| u32::try_from(n.max(0)).unwrap_or(u32::MAX)),
        timeout_seconds: timeout(record, interval),
        target: finish_target(target, &mut findings),
        warnings: findings.warnings,
        secrets: findings.secrets,
        channel_source_ids: notification_ids(record),
        kuma_type,
    })))
}

fn finish_target(target: Option<Target>, findings: &mut Findings) -> Result<Target, Vec<String>> {
    match target {
        Some(target) if findings.reasons.is_empty() => Ok(target),
        _ => {
            if findings.reasons.is_empty() {
                findings.reasons.push("Configuration incomplète".into());
            }
            Err(std::mem::take(&mut findings.reasons))
        }
    }
}

fn positive_u32(value: Option<i64>) -> Option<u32> {
    value.filter(|n| *n > 0).map(|n| u32::try_from(n).unwrap_or(u32::MAX))
}

fn timeout(record: &Record, interval: u32) -> u32 {
    match record.f64("timeout") {
        Some(seconds) if seconds > 0.0 => (seconds.ceil().min(f64::from(u32::MAX))) as u32,
        _ => (interval * 4 / 5).max(1),
    }
}

/// `notificationIDList` : `{"1": true, "2": false}` dans l'export JSON, injecté à l'identique pour SQLite.
fn notification_ids(record: &Record) -> Vec<i64> {
    let Ok(Some(Value::Object(list))) = record.json(&["notificationidlist"]) else {
        return Vec::new();
    };
    let mut ids: Vec<i64> = list
        .iter()
        .filter(|(_, enabled)| !matches!(enabled, Value::Bool(false) | Value::Null))
        .filter_map(|(id, _)| id.parse().ok())
        .collect();
    ids.sort_unstable();
    ids
}

fn build_target(record: &Record, kuma_type: &str, findings: &mut Findings) -> Option<Target> {
    match kuma_type {
        "http" => http_target(record, HttpKind::Plain, findings),
        "keyword" => http_target(record, HttpKind::Keyword, findings),
        "json-query" => http_target(record, HttpKind::JsonQuery, findings),
        "port" => tcp_target(record, findings),
        "ping" => host(record, findings).map(|host| Target::Icmp { host }),
        "dns" => dns_target(record, findings),
        "" => {
            findings.reasons.push("Type de moniteur absent".into());
            None
        }
        other => {
            findings.reasons.push(format!("Type « {other} » non pris en charge"));
            None
        }
    }
}

fn host(record: &Record, findings: &mut Findings) -> Option<String> {
    let host = record.str("hostname");
    if host.is_none() {
        findings.reasons.push("Nom d'hôte absent".into());
    }
    host
}

fn tcp_target(record: &Record, findings: &mut Findings) -> Option<Target> {
    let host = host(record, findings);
    let port = record
        .i64("port")
        .and_then(|port| u16::try_from(port).ok())
        .filter(|port| *port > 0);
    if port.is_none() {
        findings.reasons.push("Port absent ou invalide".into());
    }
    Some(Target::Tcp {
        host: host?,
        port: port?,
    })
}

fn http_target(record: &Record, kind: HttpKind, findings: &mut Findings) -> Option<Target> {
    let url = url(record, findings);
    let method = method(record, findings);
    let headers = headers(record, findings);
    let body = body(record, findings);
    let auth = auth(record, findings);
    let expected_status = expected_status(record, findings);
    let content = (kind == HttpKind::Keyword).then(|| keyword(record, findings)).flatten();
    let assertions = if kind == HttpKind::JsonQuery {
        json_assertion(record, findings).into_iter().collect()
    } else {
        Vec::new()
    };
    let max_redirects = max_redirects(record, findings);
    http_warnings(record, findings);

    Some(Target::Http(HttpTarget {
        url: url?,
        method,
        headers,
        body,
        auth,
        expected_status,
        content,
        assertions,
        max_redirects,
    }))
}

fn url(record: &Record, findings: &mut Findings) -> Option<String> {
    let url = record.str("url").filter(|url| {
        let lower = url.to_ascii_lowercase();
        lower.starts_with("http://") || lower.starts_with("https://")
    });
    match &url {
        None => findings.reasons.push("URL absente ou non HTTP(S)".into()),
        Some(url) if has_embedded_credentials(url) => findings.secrets.push("url".into()),
        Some(_) => {}
    }
    url
}

fn has_embedded_credentials(url: &str) -> bool {
    let authority = url.split_once("://").map_or("", |(_, rest)| rest);
    authority.split(['/', '?', '#']).next().is_some_and(|a| a.contains('@'))
}

fn method(record: &Record, findings: &mut Findings) -> Method {
    let Some(raw) = record.str("method") else {
        return Method::Get;
    };
    match raw.to_ascii_uppercase().as_str() {
        "GET" => Method::Get,
        "HEAD" => Method::Head,
        "POST" => Method::Post,
        "PUT" => Method::Put,
        "PATCH" => Method::Patch,
        "DELETE" => Method::Delete,
        _ => {
            findings.reasons.push(format!("Méthode « {raw} » non prise en charge"));
            Method::Get
        }
    }
}

fn headers(record: &Record, findings: &mut Findings) -> Vec<(String, String)> {
    let object = match record.json(&["headers"]) {
        Ok(None) => return Vec::new(),
        Ok(Some(Value::Object(object))) => object,
        _ => {
            findings
                .reasons
                .push("En-têtes illisibles : un objet JSON est attendu".into());
            return Vec::new();
        }
    };
    let mut headers = Vec::new();
    for (name, value) in object {
        let Some(value) = scalar_text(&value) else {
            findings
                .reasons
                .push(format!("Valeur de l'en-tête « {name} » non textuelle"));
            continue;
        };
        if is_sensitive_header(&name) {
            findings.secrets.push(format!("header:{name}"));
        }
        headers.push((name, value));
    }
    headers
}

fn scalar_text(value: &Value) -> Option<String> {
    match value {
        Value::String(text) => Some(text.clone()),
        Value::Number(number) => Some(number.to_string()),
        Value::Bool(flag) => Some(flag.to_string()),
        _ => None,
    }
}

fn is_sensitive_header(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    SENSITIVE_HEADER_HINTS.iter().any(|hint| name.contains(hint))
}

/// Pulsamet n'envoie que du JSON : tout autre corps ou encodage est refusé plutôt que converti.
fn body(record: &Record, findings: &mut Findings) -> Option<String> {
    let body = record.raw_str("body").filter(|body| !body.trim().is_empty())?;
    let encoding = record.str("httpbodyencoding").map(|e| e.to_lowercase());
    if encoding.as_deref().is_some_and(|e| e != "json") {
        findings
            .reasons
            .push("Encodage du corps non JSON non pris en charge".into());
    } else if serde_json::from_str::<Value>(&body).is_err() {
        findings
            .reasons
            .push("Corps de requête non JSON non pris en charge".into());
    }
    Some(body)
}

fn auth(record: &Record, findings: &mut Findings) -> Auth {
    let method = record.str("authmethod").map(|m| m.to_lowercase());
    let user = record.raw_str("basicauthuser");
    match method.as_deref() {
        None | Some("" | "null" | "none") if user.is_none() => Auth::None,
        None | Some("" | "null" | "none" | "basic") => basic_auth(record, user, findings),
        Some(other) => {
            findings
                .reasons
                .push(format!("Authentification « {other} » non prise en charge"));
            Auth::None
        }
    }
}

fn basic_auth(record: &Record, user: Option<String>, findings: &mut Findings) -> Auth {
    let Some(username) = user else {
        findings
            .reasons
            .push("Authentification basique sans identifiant".into());
        return Auth::None;
    };
    let password = record.raw_str("basicauthpass").unwrap_or_default();
    findings.secrets.push("basic_auth_pass".into());
    Auth::Basic { username, password }
}

fn expected_status(record: &Record, findings: &mut Findings) -> Vec<(u16, u16)> {
    let codes = match record.json(&["acceptedstatuscodes", "acceptedstatuscodesjson"]) {
        Ok(Some(Value::Array(codes))) if !codes.is_empty() => codes,
        Ok(None | Some(Value::Array(_))) => return vec![(200, 299)],
        _ => {
            findings.reasons.push("Codes HTTP acceptés illisibles".into());
            return Vec::new();
        }
    };
    let ranges: Vec<_> = codes
        .iter()
        .map(|code| scalar_text(code).and_then(|code| parse_status_range(&code)))
        .collect();
    if ranges.iter().any(Option::is_none) {
        findings
            .reasons
            .push("Plage de codes HTTP acceptés non prise en charge".into());
    }
    ranges.into_iter().flatten().collect()
}

fn parse_status_range(text: &str) -> Option<(u16, u16)> {
    let (low, high) = text.split_once('-').unwrap_or((text, text));
    let low: u16 = low.trim().parse().ok()?;
    let high: u16 = high.trim().parse().ok()?;
    ((100..=599).contains(&low) && (low..=599).contains(&high)).then_some((low, high))
}

fn max_redirects(record: &Record, findings: &mut Findings) -> u8 {
    let value = record.i64("maxredirects").unwrap_or(MAX_REDIRECTS).max(0);
    if value > MAX_REDIRECTS {
        findings
            .warnings
            .push(format!("Redirections limitées à {MAX_REDIRECTS} (Kuma : {value})"));
    }
    u8::try_from(value.min(MAX_REDIRECTS)).unwrap_or(0)
}

fn keyword(record: &Record, findings: &mut Findings) -> Option<ContentMatch> {
    let Some(text) = record.raw_str("keyword") else {
        findings.reasons.push("Mot-clé absent".into());
        return None;
    };
    let mode = if record.bool("invertkeyword") == Some(true) {
        ContentMode::Absent
    } else {
        ContentMode::Present
    };
    Some(ContentMatch { mode, text })
}

fn json_assertion(record: &Record, findings: &mut Findings) -> Option<JsonAssertion> {
    let path = record
        .str("jsonpath")
        .ok_or("Expression JSON absente")
        .and_then(|expr| {
            simple_json_path(&expr).ok_or("Expression JSONata complexe non convertible en chemin JSONPath")
        });
    let operator = json_operator(record);
    let value = record.raw_str("expectedvalue");
    if value.is_none() {
        findings.reasons.push("Valeur attendue absente".into());
    }
    let (path, operator) = match (path, operator) {
        (Ok(path), Ok(operator)) => (path, operator),
        (path, operator) => {
            let reasons = [path.err(), operator.err()];
            findings
                .reasons
                .extend(reasons.into_iter().flatten().map(str::to_owned));
            return None;
        }
    };
    Some(JsonAssertion {
        path,
        operator,
        value: Some(expected_value(&value?)),
    })
}

fn json_operator(record: &Record) -> Result<AssertionOperator, &'static str> {
    match record.str("jsonpathoperator").as_deref() {
        None | Some("==") => Ok(AssertionOperator::Equals),
        Some("!=") => Ok(AssertionOperator::NotEquals),
        Some("<") => Ok(AssertionOperator::LessThan),
        Some("<=") => Ok(AssertionOperator::LessOrEqual),
        Some(">") => Ok(AssertionOperator::GreaterThan),
        Some(">=") => Ok(AssertionOperator::GreaterOrEqual),
        Some(_) => Err("Opérateur de comparaison JSON non pris en charge"),
    }
}

/// Kuma compare du texte : un nombre ou booléen littéral devient une valeur JSON typée.
fn expected_value(text: &str) -> Value {
    serde_json::from_str::<Value>(text.trim())
        .ok()
        .filter(|value| value.is_number() || value.is_boolean())
        .unwrap_or_else(|| Value::String(text.to_owned()))
}

/// Convertit `a.b[0]` ou `$.a.b[0]` en `$.a.b[0]` ; toute autre expression JSONata est refusée.
fn simple_json_path(expression: &str) -> Option<String> {
    let expression = expression.trim();
    let body = match expression.strip_prefix('$') {
        Some(rest) => rest.strip_prefix('.')?,
        None => expression,
    };
    if body.split('.').all(is_simple_segment) {
        Some(format!("$.{body}"))
    } else {
        None
    }
}

fn is_simple_segment(segment: &str) -> bool {
    let name_end = segment.find('[').unwrap_or(segment.len());
    let (name, mut indexes) = segment.split_at(name_end);
    if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return false;
    }
    while let Some(rest) = indexes.strip_prefix('[') {
        let Some((digits, tail)) = rest.split_once(']') else {
            return false;
        };
        if digits.is_empty() || !digits.chars().all(|c| c.is_ascii_digit()) {
            return false;
        }
        indexes = tail;
    }
    indexes.is_empty()
}

fn dns_target(record: &Record, findings: &mut Findings) -> Option<Target> {
    let name = host(record, findings);
    let record_type = record_type(record, findings);
    let resolver = resolver(record, findings);
    Some(Target::Dns(DnsTarget {
        name: name?,
        record_type: record_type?,
        expected: None,
        resolver,
    }))
}

fn record_type(record: &Record, findings: &mut Findings) -> Option<RecordType> {
    let raw = record.str("dnsresolvetype").unwrap_or_else(|| "A".into());
    let record_type = match raw.to_ascii_uppercase().as_str() {
        "A" => RecordType::A,
        "AAAA" => RecordType::Aaaa,
        "CNAME" => RecordType::Cname,
        "MX" => RecordType::Mx,
        "TXT" => RecordType::Txt,
        "NS" => RecordType::Ns,
        _ => {
            findings
                .reasons
                .push(format!("Type d'enregistrement DNS « {raw} » non pris en charge"));
            return None;
        }
    };
    Some(record_type)
}

/// Le port du moniteur DNS de Kuma est celui du résolveur ; 53 à défaut.
fn resolver(record: &Record, findings: &mut Findings) -> Option<SocketAddr> {
    let raw = record.str("dnsresolveserver")?;
    if let Ok(address) = raw.parse::<SocketAddr>() {
        return Some(address);
    }
    let port = record
        .i64("port")
        .and_then(|port| u16::try_from(port).ok())
        .filter(|port| *port > 0)
        .unwrap_or(DEFAULT_DNS_PORT);
    match raw.parse::<IpAddr>() {
        Ok(ip) => Some(SocketAddr::new(ip, port)),
        Err(_) => {
            findings
                .reasons
                .push("Résolveur DNS : une adresse IP est attendue".into());
            None
        }
    }
}

fn http_warnings(record: &Record, findings: &mut Findings) {
    let warnings = [
        (
            record.bool("ignoretls") == Some(true),
            "Vérification TLS désactivée dans Kuma (ignoreTls) : Pulsamet vérifie toujours le certificat",
        ),
        (
            record.bool("expirynotification") == Some(true),
            "Alerte d'expiration du certificat non prise en charge",
        ),
        (
            record.i64("proxyid").is_some_and(|id| id != 0),
            "Proxy non pris en charge",
        ),
    ];
    push_enabled(warnings, findings);
}

fn common_warnings(record: &Record, findings: &mut Findings) {
    let has_items = |keys: &[&str]| matches!(record.json(keys), Ok(Some(Value::Array(items))) if !items.is_empty());
    let warnings = [
        (
            record.i64("resendinterval").is_some_and(|n| n > 0),
            "Renvoi périodique des notifications (resendInterval) non pris en charge",
        ),
        (has_items(&["tags"]), "Étiquettes (tags) non importées"),
        (
            has_items(&["conditions"]),
            "Conditions du moniteur non prises en charge",
        ),
    ];
    push_enabled(warnings, findings);
}

fn push_enabled<const N: usize>(checks: [(bool, &str); N], findings: &mut Findings) {
    findings.warnings.extend(
        checks
            .into_iter()
            .filter(|(enabled, _)| *enabled)
            .map(|(_, message)| message.to_owned()),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_simple_json_paths_only() {
        assert_eq!(
            simple_json_path("data.items[0].status").as_deref(),
            Some("$.data.items[0].status")
        );
        assert_eq!(simple_json_path("$.a.b").as_deref(), Some("$.a.b"));
        assert_eq!(simple_json_path("a[0][1]").as_deref(), Some("$.a[0][1]"));
        for complex in ["$sum(a.b)", "a.b[x>1]", "$", "a-b", "a..b", "a[", "a[]", "$$.a"] {
            assert_eq!(simple_json_path(complex), None, "{complex}");
        }
    }

    #[test]
    fn parses_status_ranges() {
        assert_eq!(parse_status_range("200-299"), Some((200, 299)));
        assert_eq!(parse_status_range("301"), Some((301, 301)));
        assert_eq!(parse_status_range("299-200"), None);
        assert_eq!(parse_status_range("2xx"), None);
        assert_eq!(parse_status_range("700"), None);
    }
}
