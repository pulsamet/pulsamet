//! Saisie d'un moniteur, commune au tableau de bord et à l'API.
//!
//! Les règles simples sont portées par la structure ; les contrôles qui dépendent de plusieurs
//! champs (en-têtes, authentification, politique réseau) réutilisent les validations des sondes.
//! Un secret laissé vide à la modification est conservé ; il n'est jamais renvoyé au client.

use std::collections::BTreeMap;
use std::net::{IpAddr, SocketAddr};

use laravel::db::Json;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::InvalidInput;
use pulsamet_monitoring::{AssertionOperator, Auth, HttpTarget, JsonAssertion, Method, RecordType, headers};
use serde_json::{Value, json};

use crate::config::monitoring::Monitoring;
use crate::models::{
    DnsSettings, HeaderSetting, HttpSettings, Monitor, MonitorSecrets, MonitorState, MonitorType, NotificationChannel,
    parse_method,
};
use crate::monitoring::{domains, heartbeat, scheduler};

pub const INTERVALS: [i32; 5] = [20, 30, 60, 300, 600];

#[laravel::input]
#[validate(authenticated)]
pub struct MonitorInput {
    #[validate(required, max_length(255))]
    pub name: String,
    pub site_id: Option<i64>,
    #[serde(rename = "type")]
    pub kind: MonitorType,

    #[validate(max_length(2048))]
    pub url: Option<String>,
    pub method: Option<String>,
    #[serde(default)]
    pub headers: Vec<HeaderInput>,
    #[validate(max_length(65536))]
    pub body: Option<String>,
    pub auth_mode: Option<String>,
    pub auth_username: Option<String>,
    pub auth_password: Option<String>,
    pub auth_token: Option<String>,
    pub auth_header: Option<String>,
    pub auth_value: Option<String>,
    pub expected_status: Option<String>,
    pub content_match_mode: Option<String>,
    #[validate(max_length(1024))]
    pub content_match_text: Option<String>,
    #[serde(default)]
    pub assertions: Vec<AssertionInput>,
    #[validate(min_value(0), max_value(10))]
    pub max_redirects: Option<u8>,
    /// Confirmation explicite pour POST, PUT, PATCH ou DELETE, répétés à chaque contrôle.
    #[serde(default)]
    pub accept_side_effects: bool,

    #[validate(max_length(255))]
    pub host: Option<String>,
    #[validate(min_value(1), max_value(65535))]
    pub port: Option<u16>,

    #[validate(max_length(255))]
    pub dns_name: Option<String>,
    pub dns_record_type: Option<String>,
    #[validate(max_length(512))]
    pub dns_expected: Option<String>,
    pub dns_resolver: Option<String>,

    #[validate(required)]
    pub interval_seconds: i32,
    #[validate(required, min_value(1), max_value(60))]
    pub timeout_seconds: i32,
    #[validate(required, min_value(0), max_value(10))]
    pub max_retries: i16,
    #[validate(required, min_value(5), max_value(600))]
    pub retry_interval_seconds: i32,
    #[validate(min_value(50), max_value(60000))]
    pub slow_threshold_ms: Option<i32>,
    #[validate(min_value(1), max_value(1440))]
    pub heartbeat_grace_minutes: Option<i32>,

    #[serde(default)]
    pub channel_ids: Vec<i64>,
    #[serde(default)]
    pub domain_check_enabled: bool,
    pub domain_thresholds: Option<String>,
}

#[laravel::input]
pub struct HeaderInput {
    #[validate(required, max_length(256))]
    pub name: String,
    /// Vide pour un en-tête sensible déjà enregistré : la valeur actuelle est gardée.
    #[validate(max_length(8192))]
    pub value: Option<String>,
    #[serde(default)]
    pub sensitive: bool,
}

#[laravel::input]
pub struct AssertionInput {
    #[validate(required, max_length(512))]
    pub path: String,
    #[validate(required)]
    pub operator: String,
    pub value: Option<Value>,
}

/// Valeurs prêtes à enregistrer.
struct Draft {
    target_host: Option<String>,
    target_port: Option<i32>,
    url: Option<String>,
    method: Option<String>,
    content_match_mode: Option<String>,
    content_match_text: Option<String>,
    http: Option<HttpSettings>,
    dns: Option<DnsSettings>,
    auth_mode: String,
    secrets: MonitorSecrets,
    thresholds: Vec<i64>,
}

impl MonitorInput {
    /// Moniteur HTTP avec les réglages par défaut d'un nouveau moniteur.
    pub fn http_defaults(name: String, site_id: i64, url: String, channel_ids: Vec<i64>) -> Self {
        Self {
            name,
            site_id: Some(site_id),
            kind: MonitorType::Http,
            url: Some(url),
            method: Some("GET".into()),
            headers: Vec::new(),
            body: None,
            auth_mode: Some("none".into()),
            auth_username: None,
            auth_password: None,
            auth_token: None,
            auth_header: None,
            auth_value: None,
            expected_status: Some("200-299".into()),
            content_match_mode: None,
            content_match_text: None,
            assertions: Vec::new(),
            max_redirects: Some(5),
            accept_side_effects: false,
            host: None,
            port: None,
            dns_name: None,
            dns_record_type: None,
            dns_expected: None,
            dns_resolver: None,
            interval_seconds: 60,
            timeout_seconds: 10,
            max_retries: 2,
            retry_interval_seconds: 15,
            slow_threshold_ms: None,
            heartbeat_grace_minutes: None,
            channel_ids,
            domain_check_enabled: true,
            domain_thresholds: Some("30, 15, 7, 3, 1".into()),
        }
    }
}

pub async fn create(input: MonitorInput, settings: &Monitoring) -> laravel::Result<Monitor> {
    let draft = draft(&input, None, settings)?;
    let channels = channel_ids(&input.channel_ids).await?;
    let now = crate::monitoring::now();
    // Échéance initiale étalée sur l'intervalle pour éviter que tous les moniteurs tombent ensemble.
    let offset = i64::from(laravel::str::uuid().as_u128() as u32 % input.interval_seconds.max(1) as u32);
    let heartbeat = input.kind == MonitorType::Heartbeat;
    let grace_seconds = grace_seconds(&input);
    let next_check_at = if heartbeat {
        heartbeat::first_check_at(input.kind, input.interval_seconds, grace_seconds, now)
    } else {
        now + offset.seconds()
    };

    let monitor = create!(Monitor {
        site_id: input.site_id,
        name: &input.name,
        kind: input.kind,
        target_host: draft.target_host,
        target_port: draft.target_port,
        url: draft.url,
        method: draft.method,
        content_match_mode: draft.content_match_mode,
        content_match_text: draft.content_match_text,
        http: draft.http,
        dns: draft.dns,
        auth_mode: draft.auth_mode,
        secrets: Some(draft.secrets),
        interval_seconds: input.interval_seconds,
        timeout_ms: input.timeout_seconds * 1000,
        max_retries: max_retries(&input),
        retry_interval_seconds: input.retry_interval_seconds,
        slow_threshold_ms: slow_threshold_ms(&input),
        slow_streak: 0,
        slow_reported: false,
        heartbeat_token: heartbeat.then(heartbeat::new_token),
        heartbeat_grace_seconds: grace_seconds,
        enabled: true,
        state: MonitorState::Unknown,
        next_check_at: Some(next_check_at),
        failure_count: 0,
        config_version: 1,
        domain_check_enabled: input.domain_check_enabled && !heartbeat,
        behind_cloudflare: false,
        domain_thresholds: Json(draft.thresholds),
    })
    .await?;

    let mut monitor = monitor;
    let domain = domains::registered_domain_of(&monitor);
    update!(monitor {
        registered_domain: domain
    })
    .await?;
    monitor.channels().sync(channels).await?;
    domains::queue_first_check(&monitor).await?;

    Ok(monitor)
}

pub async fn update(monitor: &mut Monitor, input: MonitorInput, settings: &Monitoring) -> laravel::Result<()> {
    let draft = draft(&input, Some(monitor), settings)?;
    let channels = channel_ids(&input.channel_ids).await?;
    let before = (
        monitor.target(),
        monitor.interval_seconds,
        monitor.timeout_ms,
        monitor.max_retries,
        monitor.kind,
        monitor.heartbeat_grace_seconds,
    );

    let slow_threshold_ms = slow_threshold_ms(&input);
    let slow_threshold_changed = monitor.slow_threshold_ms != slow_threshold_ms;
    let heartbeat_token = match &monitor.heartbeat_token {
        None if input.kind == MonitorType::Heartbeat => Some(heartbeat::new_token()),
        token => token.clone(),
    };

    update!(monitor {
        site_id: input.site_id,
        name: &input.name,
        kind: input.kind,
        target_host: draft.target_host,
        target_port: draft.target_port,
        url: draft.url,
        method: draft.method,
        content_match_mode: draft.content_match_mode,
        content_match_text: draft.content_match_text,
        http: draft.http,
        dns: draft.dns,
        auth_mode: draft.auth_mode,
        secrets: Some(draft.secrets),
        interval_seconds: input.interval_seconds,
        timeout_ms: input.timeout_seconds * 1000,
        max_retries: max_retries(&input),
        retry_interval_seconds: input.retry_interval_seconds,
        slow_threshold_ms: slow_threshold_ms,
        heartbeat_token: heartbeat_token,
        heartbeat_grace_seconds: grace_seconds(&input),
        domain_check_enabled: input.domain_check_enabled && input.kind != MonitorType::Heartbeat,
        domain_thresholds: Json(draft.thresholds),
    })
    .await?;
    let domain = domains::registered_domain_of(monitor);
    update!(monitor {
        registered_domain: domain
    })
    .await?;
    monitor.channels().sync(channels).await?;
    domains::queue_first_check(monitor).await?;

    if slow_threshold_changed {
        update!(monitor {
            slow_streak: 0,
            slow_reported: false,
        })
        .await?;
    }

    let after = (
        monitor.target(),
        monitor.interval_seconds,
        monitor.timeout_ms,
        monitor.max_retries,
        monitor.kind,
        monitor.heartbeat_grace_seconds,
    );
    if before != after {
        scheduler::restart(monitor).await?;
    }

    Ok(())
}

fn grace_seconds(input: &MonitorInput) -> i32 {
    input
        .heartbeat_grace_minutes
        .map_or(heartbeat::DEFAULT_GRACE_SECONDS, |minutes| minutes * 60)
}

/// Une absence de signal est une absence : pas de nouvelle tentative pour une tâche planifiée.
fn max_retries(input: &MonitorInput) -> i16 {
    if input.kind == MonitorType::Heartbeat {
        0
    } else {
        input.max_retries
    }
}

fn slow_threshold_ms(input: &MonitorInput) -> Option<i32> {
    input.slow_threshold_ms.filter(|_| input.kind != MonitorType::Heartbeat)
}

async fn channel_ids(ids: &[i64]) -> laravel::Result<Vec<i64>> {
    NotificationChannel::query()
        .filter(NotificationChannel::id.is_in(ids.to_vec()))
        .pluck(NotificationChannel::id)
        .await
}

fn draft(input: &MonitorInput, existing: Option<&Monitor>, settings: &Monitoring) -> laravel::Result<Draft> {
    let mut errors = InvalidInput::new();
    if input.kind == MonitorType::Heartbeat {
        if !heartbeat::INTERVALS.contains(&input.interval_seconds) {
            errors.add("interval_seconds", "Choisissez une fréquence proposée dans la liste.");
        }
    } else if !INTERVALS.contains(&input.interval_seconds) {
        errors.add("interval_seconds", "Choisissez 20 s, 30 s, 1 min, 5 min ou 10 min.");
    }
    let thresholds = thresholds(input.domain_thresholds.as_deref(), &mut errors);
    let previous = existing.map(Monitor::decrypted_secrets).unwrap_or_default();

    let mut draft = Draft {
        target_host: None,
        target_port: None,
        url: None,
        method: None,
        content_match_mode: None,
        content_match_text: None,
        http: None,
        dns: None,
        auth_mode: "none".to_owned(),
        secrets: MonitorSecrets::default(),
        thresholds,
    };

    match input.kind {
        MonitorType::Http => http(input, &previous, settings, &mut draft, &mut errors),
        MonitorType::Tcp => {
            draft.target_host = host(input.host.as_deref(), "host", settings, &mut errors);
            match input.port {
                Some(port) if settings.network_policy().permits_port(port) => draft.target_port = Some(i32::from(port)),
                Some(_) => {
                    errors.add("port", "Ce port n'est pas autorisé par la politique de l'instance.");
                }
                None => {
                    errors.add("port", "Indiquez le port à joindre.");
                }
            }
        }
        MonitorType::Icmp => draft.target_host = host(input.host.as_deref(), "host", settings, &mut errors),
        MonitorType::Dns => dns(input, settings, &mut draft, &mut errors),
        MonitorType::Heartbeat => {}
    }

    if errors.is_empty() {
        Ok(draft)
    } else {
        Err(errors.into())
    }
}

fn http(
    input: &MonitorInput,
    previous: &MonitorSecrets,
    settings: &Monitoring,
    draft: &mut Draft,
    errors: &mut InvalidInput,
) {
    let Some(url) = input.url.clone().filter(|url| !url.is_empty()) else {
        errors.add("url", "Indiquez l'URL à contrôler.");
        return;
    };
    let method = input.method.as_deref().and_then(parse_method).unwrap_or(Method::Get);
    if method.may_change_data() && !input.accept_side_effects {
        errors.add(
            "accept_side_effects",
            "Cette méthode peut modifier des données à chaque contrôle, test et nouvelle tentative : confirmez-la ou préférez un endpoint de santé sans effet de bord.",
        );
    }
    if let Ok(parsed) = url::Url::parse(&url)
        && let Some(url::Host::Ipv4(_) | url::Host::Ipv6(_)) = parsed.host()
        && let Some(ip) = parsed
            .host_str()
            .and_then(|host| host.trim_matches(['[', ']']).parse::<IpAddr>().ok())
        && !settings.network_policy().permits(ip)
    {
        errors.add(
            "url",
            "Cette adresse n'est pas publique ; l'administrateur doit l'autoriser explicitement.",
        );
    }

    let auth = auth(input, previous, errors);
    let mut header_secrets = BTreeMap::new();
    let mut settings_headers = Vec::new();
    let mut plain_headers = Vec::new();
    for (index, header) in input.headers.iter().enumerate() {
        let sensitive = header.sensitive || headers::is_sensitive(&header.name);
        let value = header
            .value
            .clone()
            .filter(|value| !value.is_empty())
            .or_else(|| sensitive.then(|| previous.headers.get(&header.name).cloned()).flatten());
        let Some(value) = value else {
            errors.add(format!("headers.{index}.value"), "Indiquez la valeur de l'en-tête.");
            continue;
        };
        plain_headers.push((header.name.clone(), value.clone()));
        settings_headers.push(HeaderSetting {
            name: header.name.clone(),
            value: (!sensitive).then(|| value.clone()),
            sensitive,
        });
        if sensitive {
            header_secrets.insert(header.name.clone(), value);
        }
    }

    let content = match input.content_match_mode.as_deref() {
        Some("present" | "absent") => match input.content_match_text.as_deref().filter(|text| !text.is_empty()) {
            Some(text) => Some((input.content_match_mode.clone().unwrap_or_default(), text.to_owned())),
            None => {
                errors.add("content_match_text", "Indiquez le texte à rechercher.");
                None
            }
        },
        _ => None,
    };
    let mut assertions = Vec::new();
    for (index, assertion) in input.assertions.iter().enumerate() {
        match parse_enum::<AssertionOperator>(&assertion.operator) {
            Some(operator) => assertions.push(JsonAssertion {
                path: assertion.path.clone(),
                operator,
                value: assertion.value.clone(),
            }),
            None => {
                errors.add(format!("assertions.{index}.operator"), "Opérateur inconnu.");
            }
        }
    }
    let expected_status = match parse_status_ranges(input.expected_status.as_deref().unwrap_or("200-299")) {
        Some(ranges) => ranges,
        None => {
            errors.add(
                "expected_status",
                "Utilisez des codes ou des plages, ex. « 200-299, 301 ».",
            );
            vec![(200, 299)]
        }
    };
    let body = input.body.clone().filter(|body| !body.trim().is_empty());
    let max_redirects = input.max_redirects.unwrap_or(5);

    let target = HttpTarget {
        url: url.clone(),
        method,
        headers: plain_headers,
        body: body.clone(),
        auth: auth.clone(),
        expected_status: expected_status.clone(),
        content: content.as_ref().map(|(mode, text)| pulsamet_monitoring::ContentMatch {
            mode: if mode == "absent" {
                pulsamet_monitoring::ContentMode::Absent
            } else {
                pulsamet_monitoring::ContentMode::Present
            },
            text: text.clone(),
        }),
        assertions: assertions.clone(),
        max_redirects,
    };
    if let Err(message) = headers::validate_target(&target) {
        errors.add(field_for(&message), message);
    }
    if url.starts_with("http://") && !matches!(auth, Auth::None) {
        errors.add(
            "auth_mode",
            "Des identifiants ne peuvent pas être envoyés sur HTTP non chiffré.",
        );
    }

    draft.url = Some(url);
    draft.method = Some(method.as_str().to_owned());
    draft.content_match_mode = content.as_ref().map(|(mode, _)| mode.clone());
    draft.content_match_text = content.map(|(_, text)| text);
    draft.auth_mode = auth_mode(&auth).to_owned();
    draft.secrets = MonitorSecrets {
        auth,
        headers: header_secrets,
    };
    draft.http = Some(HttpSettings {
        version: 1,
        headers: settings_headers,
        body,
        expected_status,
        assertions,
        max_redirects,
    });
}

/// Associe un message de validation des sondes au champ concerné du formulaire.
fn field_for(message: &str) -> &'static str {
    let lower = message.to_lowercase();
    if lower.contains("en-tête") {
        "headers"
    } else if lower.contains("corps") || lower.contains("json") && !lower.contains("chemin") {
        "body"
    } else if lower.contains("chemin") || lower.contains("assertion") {
        "assertions"
    } else if lower.contains("head") || lower.contains("méthode") {
        "method"
    } else if lower.contains("authentification") || lower.contains("identifiant") {
        "auth_mode"
    } else if lower.contains("code") || lower.contains("plage") {
        "expected_status"
    } else if lower.contains("redirection") {
        "max_redirects"
    } else {
        "url"
    }
}

fn auth(input: &MonitorInput, previous: &MonitorSecrets, errors: &mut InvalidInput) -> Auth {
    let given = |value: &Option<String>| value.clone().filter(|value| !value.is_empty());
    let mode = input.auth_mode.as_deref().unwrap_or("none");
    let auth = match (mode, &previous.auth) {
        ("none", _) => Some(Auth::None),
        ("basic", Auth::Basic { password, .. }) => Some(Auth::Basic {
            username: given(&input.auth_username).unwrap_or_default(),
            password: given(&input.auth_password).unwrap_or_else(|| password.clone()),
        }),
        ("basic", _) => given(&input.auth_password).map(|password| Auth::Basic {
            username: given(&input.auth_username).unwrap_or_default(),
            password,
        }),
        ("bearer", Auth::Bearer { token }) => Some(Auth::Bearer {
            token: given(&input.auth_token).unwrap_or_else(|| token.clone()),
        }),
        ("bearer", _) => given(&input.auth_token).map(|token| Auth::Bearer { token }),
        ("api_key", Auth::ApiKey { value, .. }) => Some(Auth::ApiKey {
            header: given(&input.auth_header).unwrap_or_else(|| "X-API-Key".to_owned()),
            value: given(&input.auth_value).unwrap_or_else(|| value.clone()),
        }),
        ("api_key", _) => given(&input.auth_value).map(|value| Auth::ApiKey {
            header: given(&input.auth_header).unwrap_or_else(|| "X-API-Key".to_owned()),
            value,
        }),
        ("custom", Auth::Custom { value }) => Some(Auth::Custom {
            value: given(&input.auth_value).unwrap_or_else(|| value.clone()),
        }),
        ("custom", _) => given(&input.auth_value).map(|value| Auth::Custom { value }),
        _ => {
            errors.add("auth_mode", "Mode d'authentification inconnu.");
            Some(Auth::None)
        }
    };

    auth.unwrap_or_else(|| {
        errors.add("auth_mode", "Indiquez le secret de cette authentification.");
        Auth::None
    })
}

pub fn auth_mode(auth: &Auth) -> &'static str {
    match auth {
        Auth::None => "none",
        Auth::Basic { .. } => "basic",
        Auth::Bearer { .. } => "bearer",
        Auth::ApiKey { .. } => "api_key",
        Auth::Custom { .. } => "custom",
    }
}

fn dns(input: &MonitorInput, settings: &Monitoring, draft: &mut Draft, errors: &mut InvalidInput) {
    let Some(name) = input.dns_name.clone().filter(|name| is_hostname(name)) else {
        errors.add("dns_name", "Indiquez un nom de domaine valide.");
        return;
    };
    let resolver = match input.dns_resolver.as_deref().filter(|value| !value.is_empty()) {
        None => None,
        Some(_) if !settings.custom_resolvers => {
            errors.add(
                "dns_resolver",
                "Les résolveurs personnalisés sont désactivés sur cette instance.",
            );
            None
        }
        Some(value) => match parse_resolver(value) {
            Some(address) if settings.network_policy().permits(address.ip()) => Some(address),
            Some(_) => {
                errors.add("dns_resolver", "Ce résolveur n'est pas une adresse autorisée.");
                None
            }
            None => {
                errors.add(
                    "dns_resolver",
                    "Indiquez une adresse IP, éventuellement suivie du port.",
                );
                None
            }
        },
    };

    draft.dns = Some(DnsSettings {
        version: 1,
        name: name.trim_end_matches('.').to_lowercase(),
        record_type: input
            .dns_record_type
            .as_deref()
            .map_or(Some(RecordType::A), |value| parse_enum(&value.to_uppercase()))
            .unwrap_or_else(|| {
                errors.add("dns_record_type", "Type d'enregistrement inconnu.");
                RecordType::A
            }),
        expected: input.dns_expected.clone().filter(|value| !value.is_empty()),
        resolver,
    });
}

fn parse_enum<T: serde::de::DeserializeOwned>(value: &str) -> Option<T> {
    serde_json::from_value(Value::String(value.to_owned())).ok()
}

fn parse_resolver(value: &str) -> Option<SocketAddr> {
    value
        .parse::<SocketAddr>()
        .ok()
        .or_else(|| value.parse::<IpAddr>().ok().map(|ip| SocketAddr::new(ip, 53)))
}

fn host(value: Option<&str>, field: &str, settings: &Monitoring, errors: &mut InvalidInput) -> Option<String> {
    let Some(host) = value.map(str::trim).filter(|host| !host.is_empty()) else {
        errors.add(field.to_owned(), "Indiquez l'hôte à joindre.");
        return None;
    };

    match host.trim_matches(['[', ']']).parse::<IpAddr>() {
        Ok(ip) if !settings.network_policy().permits(ip) => {
            errors.add(
                field.to_owned(),
                "Cette adresse n'est pas publique ; l'administrateur doit l'autoriser explicitement.",
            );
            None
        }
        Ok(_) => Some(host.to_owned()),
        Err(_) if is_hostname(host) => Some(host.to_lowercase()),
        Err(_) => {
            errors.add(field.to_owned(), "Indiquez un nom d'hôte ou une adresse IP valide.");
            None
        }
    }
}

fn is_hostname(value: &str) -> bool {
    let value = value.trim_end_matches('.');
    !value.is_empty()
        && value.len() <= 253
        && value.split('.').all(|label| {
            !label.is_empty()
                && label.len() <= 63
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        })
}

/// « 200-299, 301 » devient `[(200, 299), (301, 301)]`.
pub fn parse_status_ranges(value: &str) -> Option<Vec<(u16, u16)>> {
    let ranges: Option<Vec<(u16, u16)>> = value
        .split(',')
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .map(|part| {
            let (start, end) = part.split_once('-').unwrap_or((part, part));
            let (start, end) = (start.trim().parse::<u16>().ok()?, end.trim().parse::<u16>().ok()?);
            ((100..=599).contains(&start) && (start..=599).contains(&end)).then_some((start, end))
        })
        .collect();

    ranges.filter(|ranges| !ranges.is_empty())
}

pub fn format_status_ranges(ranges: &[(u16, u16)]) -> String {
    ranges
        .iter()
        .map(|(start, end)| {
            if start == end {
                start.to_string()
            } else {
                format!("{start}-{end}")
            }
        })
        .collect::<Vec<_>>()
        .join(", ")
}

fn thresholds(value: Option<&str>, errors: &mut InvalidInput) -> Vec<i64> {
    let Some(value) = value.filter(|value| !value.trim().is_empty()) else {
        return Monitor::DEFAULT_THRESHOLDS.to_vec();
    };

    let parsed: Option<Vec<i64>> = value
        .split(',')
        .map(|part| part.trim().parse::<i64>().ok().filter(|days| (1..=365).contains(days)))
        .collect();

    match parsed {
        Some(mut thresholds) if !thresholds.is_empty() && thresholds.len() <= 10 => {
            thresholds.sort_unstable_by(|a, b| b.cmp(a));
            thresholds.dedup();
            thresholds
        }
        _ => {
            errors.add(
                "domain_thresholds",
                "Indiquez des nombres de jours entre 1 et 365, séparés par des virgules.",
            );
            Monitor::DEFAULT_THRESHOLDS.to_vec()
        }
    }
}

/// Réglages renvoyés au formulaire et à l'API : jamais de valeur secrète, seulement sa présence.
pub fn editable(monitor: &Monitor) -> Value {
    let secrets = monitor.decrypted_secrets();
    let http = monitor.http.as_ref();
    let (auth_username, auth_header) = match &secrets.auth {
        Auth::Basic { username, .. } => (Some(username.clone()), None),
        Auth::ApiKey { header, .. } => (None, Some(header.clone())),
        _ => (None, None),
    };

    json!({
        "id": monitor.id,
        "name": monitor.name,
        "site_id": monitor.site_id,
        "type": monitor.kind,
        "url": monitor.url,
        "method": monitor.method,
        "headers": http.map(|http| http.headers.iter().map(|header| json!({
            "name": header.name,
            "value": header.value,
            "sensitive": header.sensitive,
            "has_secret": header.sensitive && secrets.headers.contains_key(&header.name),
        })).collect::<Vec<_>>()).unwrap_or_default(),
        "body": http.and_then(|http| http.body.clone()),
        "auth_mode": monitor.auth_mode,
        "auth_username": auth_username,
        "auth_header": auth_header,
        "has_auth_secret": !matches!(secrets.auth, Auth::None),
        "expected_status": http.map(|http| format_status_ranges(&http.expected_status)).unwrap_or_else(|| "200-299".to_owned()),
        "content_match_mode": monitor.content_match_mode,
        "content_match_text": monitor.content_match_text,
        "assertions": http.map(|http| http.assertions.clone()).unwrap_or_default(),
        "max_redirects": http.map_or(5, |http| http.max_redirects),
        "host": monitor.target_host,
        "port": monitor.target_port,
        "dns_name": monitor.dns.as_ref().map(|dns| dns.name.clone()),
        "dns_record_type": monitor.dns.as_ref().map(|dns| dns.record_type),
        "dns_expected": monitor.dns.as_ref().and_then(|dns| dns.expected.clone()),
        "dns_resolver": monitor.dns.as_ref().and_then(|dns| dns.resolver.map(|resolver| resolver.to_string())),
        "interval_seconds": monitor.interval_seconds,
        "timeout_seconds": monitor.timeout_ms / 1000,
        "max_retries": monitor.max_retries,
        "retry_interval_seconds": monitor.retry_interval_seconds,
        "slow_threshold_ms": monitor.slow_threshold_ms,
        "heartbeat_grace_minutes": monitor.heartbeat_grace_seconds / 60,
        "domain_check_enabled": monitor.domain_check_enabled,
        "domain_thresholds": monitor.domain_thresholds.iter().map(i64::to_string).collect::<Vec<_>>().join(", "),
        "enabled": monitor.enabled,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_ranges_round_trip() {
        let ranges = parse_status_ranges("200-299, 301,404").unwrap();

        assert_eq!(ranges, [(200, 299), (301, 301), (404, 404)]);
        assert_eq!(format_status_ranges(&ranges), "200-299, 301, 404");
        assert!(parse_status_ranges("299-200").is_none());
        assert!(parse_status_ranges("abc").is_none());
    }
}
