use std::collections::BTreeMap;

use laravel::auth::{Access, policy};
use laravel::crypt::Encrypted;
use laravel::db::{self, Json};
use laravel::model::{BelongsTo, BelongsToMany, Faker, HasMany, HasOne, IntoCreate, create, factory, model};
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use pulsamet_monitoring::{
    Auth, ContentMatch, ContentMode, DnsTarget, HttpTarget, JsonAssertion, Method, RecordType, Target,
};
use serde::{Deserialize, Serialize};

use crate::models::{NotificationChannel, Site, SiteRole, User};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum MonitorType {
    Http,
    Icmp,
    Tcp,
    Dns,
    Heartbeat,
}

impl MonitorType {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Http => "http",
            Self::Icmp => "icmp",
            Self::Tcp => "tcp",
            Self::Dns => "dns",
            Self::Heartbeat => "heartbeat",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum MonitorState {
    Unknown,
    Up,
    Suspect,
    Down,
    Paused,
}

/// Réglages HTTP non secrets, versionnés pour faire évoluer le format sans migration.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, db::Json)]
pub struct HttpSettings {
    pub version: u8,
    /// En-têtes en clair ; ceux marqués sensibles ont leur valeur dans les secrets chiffrés.
    pub headers: Vec<HeaderSetting>,
    pub body: Option<String>,
    pub expected_status: Vec<(u16, u16)>,
    pub assertions: Vec<JsonAssertion>,
    pub max_redirects: u8,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HeaderSetting {
    pub name: String,
    /// Absente pour un en-tête sensible.
    pub value: Option<String>,
    pub sensitive: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, db::Json)]
pub struct DnsSettings {
    pub version: u8,
    pub name: String,
    pub record_type: RecordType,
    pub expected: Option<String>,
    pub resolver: Option<std::net::SocketAddr>,
}

/// Valeurs secrètes d'un moniteur, chiffrées au repos et jamais renvoyées par l'API.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, db::Json)]
pub struct MonitorSecrets {
    pub auth: Auth,
    pub headers: BTreeMap<String, String>,
}

#[model]
pub struct Monitor {
    #[key]
    pub id: Uuid,
    pub site_id: Option<i64>,
    pub name: String,
    #[column("type")]
    pub kind: MonitorType,
    pub target_host: Option<String>,
    pub target_port: Option<i32>,
    pub url: Option<String>,
    pub method: Option<String>,
    pub content_match_mode: Option<String>,
    pub content_match_text: Option<String>,
    pub http: Option<HttpSettings>,
    pub dns: Option<DnsSettings>,
    pub auth_mode: String,
    #[serde(skip)]
    pub secrets: Option<Encrypted<MonitorSecrets>>,
    pub interval_seconds: i32,
    pub timeout_ms: i32,
    pub max_retries: i16,
    pub retry_interval_seconds: i32,
    pub enabled: bool,
    pub state: MonitorState,
    pub next_check_at: Option<Timestamp>,
    pub paused_until: Option<Timestamp>,
    pub last_check_at: Option<Timestamp>,
    pub last_latency_ms: Option<i32>,
    pub last_error_category: Option<String>,
    pub last_status_code: Option<i32>,
    pub last_error_detail: Option<String>,
    pub slow_threshold_ms: Option<i32>,
    pub slow_streak: i32,
    pub slow_reported: bool,
    #[serde(skip)]
    pub heartbeat_token: Option<String>,
    pub heartbeat_grace_seconds: i32,
    pub last_heartbeat_at: Option<Timestamp>,
    pub failure_count: i32,
    pub first_failure_at: Option<Timestamp>,
    pub config_version: i32,
    pub registered_domain: Option<String>,
    pub domain_check_enabled: bool,
    pub domain_thresholds: Json<Vec<i64>>,
    pub behind_cloudflare: bool,
    pub import_batch_id: Option<Uuid>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub site: BelongsTo<Option<Site>>,
    #[has_many]
    pub incidents: HasMany<MonitorIncident>,
    #[has_one]
    pub tls_state: HasOne<MonitorTlsState>,
    #[belongs_to_many(table = "monitor_channels", related_join_key = "channel_id")]
    pub channels: BelongsToMany<NotificationChannel>,
}

impl Monitor {
    pub const DEFAULT_THRESHOLDS: [i64; 5] = [30, 15, 7, 3, 1];

    pub fn decrypted_secrets(&self) -> MonitorSecrets {
        self.secrets.as_deref().cloned().unwrap_or_default()
    }

    /// La cible telle que la sonde la contacte, secrets compris.
    pub fn target(&self) -> Option<Target> {
        match self.kind {
            MonitorType::Http => Some(Target::Http(self.http_target()?)),
            MonitorType::Tcp => Some(Target::Tcp {
                host: self.target_host.clone()?,
                port: u16::try_from(self.target_port?).ok()?,
            }),
            MonitorType::Icmp => Some(Target::Icmp {
                host: self.target_host.clone()?,
            }),
            MonitorType::Dns => {
                let dns = self.dns.as_ref()?;
                Some(Target::Dns(DnsTarget {
                    name: dns.name.clone(),
                    record_type: dns.record_type,
                    expected: dns.expected.clone(),
                    resolver: dns.resolver,
                }))
            }
            MonitorType::Heartbeat => None,
        }
    }

    fn http_target(&self) -> Option<HttpTarget> {
        let http = self.http.as_ref()?;
        let secrets = self.decrypted_secrets();
        let headers = http
            .headers
            .iter()
            .filter_map(|header| {
                let value = match &header.value {
                    Some(value) => value.clone(),
                    None => secrets.headers.get(&header.name)?.clone(),
                };
                Some((header.name.clone(), value))
            })
            .collect();

        Some(HttpTarget {
            url: self.url.clone()?,
            method: parse_method(self.method.as_deref()?)?,
            headers,
            body: http.body.clone(),
            auth: secrets.auth,
            expected_status: http.expected_status.clone(),
            content: self.content_match(),
            assertions: http.assertions.clone(),
            max_redirects: http.max_redirects,
        })
    }

    pub fn content_match(&self) -> Option<ContentMatch> {
        let mode = match self.content_match_mode.as_deref()? {
            "present" => ContentMode::Present,
            "absent" => ContentMode::Absent,
            _ => return None,
        };

        Some(ContentMatch {
            mode,
            text: self.content_match_text.clone()?,
        })
    }

    /// Cible lisible sans secret ni paramètre d'URL.
    pub fn display_target(&self) -> String {
        match self.kind {
            MonitorType::Http => self
                .url
                .as_deref()
                .map(pulsamet_monitoring::headers::redact_url)
                .unwrap_or_default(),
            MonitorType::Tcp => format!(
                "{}:{}",
                self.target_host.as_deref().unwrap_or_default(),
                self.target_port.unwrap_or_default()
            ),
            MonitorType::Icmp => self.target_host.clone().unwrap_or_default(),
            MonitorType::Dns => self
                .dns
                .as_ref()
                .map(|dns| format!("{} {}", dns.record_type.as_str(), dns.name))
                .unwrap_or_default(),
            MonitorType::Heartbeat => String::new(),
        }
    }

    pub fn is_https(&self) -> bool {
        self.kind == MonitorType::Http && self.url.as_deref().is_some_and(|url| url.starts_with("https://"))
    }

    /// Moniteurs que l'utilisateur peut consulter.
    pub async fn visible_to(user: &User) -> laravel::Result<Vec<Self>> {
        let query = Self::query().order_by(Self::name).order_by(Self::id);
        if user.is_admin {
            return query.get().await;
        }

        let site_ids: Vec<i64> = user
            .visible_sites()
            .await?
            .into_iter()
            .map(|(site, _)| site.id)
            .collect();

        query.filter(Self::site_id.is_in(site_ids)).get().await
    }
}

pub fn parse_method(method: &str) -> Option<Method> {
    serde_json::from_value(serde_json::Value::String(method.to_owned())).ok()
}

/// Les droits suivent ceux du site associé ; un moniteur sans site relève des administrateurs.
pub struct MonitorPolicy;

#[policy]
impl MonitorPolicy {
    fn before(user: &User) -> Option<bool> {
        user.is_admin.then_some(true)
    }

    /// Sans site, seul un administrateur peut créer le moniteur (`before`).
    pub async fn create(user: &User, site: Option<Site>) -> laravel::Result<bool> {
        Ok(match site {
            Some(site) => user.role_on(&site).await? == Some(SiteRole::Manager),
            None => false,
        })
    }

    pub async fn view(user: &User, monitor: &Monitor) -> laravel::Result<Access> {
        Ok(match role(user, monitor).await? {
            Some(_) => Access::allow(),
            None => Access::deny_as_not_found(),
        })
    }

    pub async fn update(user: &User, monitor: &Monitor) -> laravel::Result<Access> {
        Ok(match role(user, monitor).await? {
            Some(SiteRole::Manager) => Access::allow(),
            Some(SiteRole::Viewer) => Access::deny("Vous pouvez consulter ce moniteur, mais pas le modifier."),
            None => Access::deny_as_not_found(),
        })
    }
}

async fn role(user: &User, monitor: &Monitor) -> laravel::Result<Option<SiteRole>> {
    let Some(site_id) = monitor.site_id else {
        return Ok(None);
    };
    let Some(site) = Site::find(site_id).await? else {
        return Ok(None);
    };

    user.role_on(&site).await
}

/// Configuration réservée aux administrateurs : canaux, maintenances, pages de statut, imports.
pub struct MonitoringPolicy;

#[policy]
impl MonitoringPolicy {
    pub fn manage(user: &User) -> bool {
        user.is_admin
    }
}

#[factory(Monitor)]
pub struct MonitorFactory;

impl MonitorFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<Monitor> {
        let http = HttpSettings {
            version: 1,
            headers: Vec::new(),
            body: None,
            expected_status: vec![(200, 299)],
            assertions: Vec::new(),
            max_redirects: 5,
        };

        create!(Monitor {
            name: fake.company(),
            kind: MonitorType::Http,
            url: format!("https://{}.example.test/health", fake.alphanumeric(8).to_lowercase()),
            method: "GET",
            http: http,
            auth_mode: "none",
            interval_seconds: 60,
            timeout_ms: 10_000,
            max_retries: 2_i16,
            retry_interval_seconds: 15,
            enabled: true,
            state: MonitorState::Unknown,
            failure_count: 0,
            slow_streak: 0,
            slow_reported: false,
            heartbeat_grace_seconds: 300,
            config_version: 1,
            domain_check_enabled: false,
            behind_cloudflare: false,
            domain_thresholds: Json(Monitor::DEFAULT_THRESHOLDS.to_vec()),
        })
    }
}

#[model]
pub struct MonitorIncident {
    #[key]
    pub id: Uuid,
    pub monitor_id: Uuid,
    pub first_failure_at: Timestamp,
    pub confirmed_at: Timestamp,
    pub ended_at: Option<Timestamp>,
    pub end_reason: Option<String>,
    pub error_category: String,
    pub status_code: Option<i32>,
    pub detail: Option<String>,
    pub attempts: i32,
    pub down_notified: bool,
    pub imported: bool,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub monitor: BelongsTo<Monitor>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum JobKind {
    Periodic,
    Retry,
    Manual,
}

impl JobKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Periodic => "periodic",
            Self::Retry => "retry",
            Self::Manual => "manual",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum JobStatus {
    Pending,
    Running,
    Done,
    /// Abandonné sans résultat : configuration changée ou moniteur suspendu entre-temps.
    Skipped,
}

/// Une tentative planifiée ; son identifiant devient celui du contrôle dans ClickHouse.
#[model]
pub struct MonitorJob {
    #[key]
    pub id: Uuid,
    pub monitor_id: Uuid,
    pub kind: JobKind,
    pub scheduled_at: Timestamp,
    pub config_version: i32,
    pub attempt: i32,
    pub status: JobStatus,
    pub lease_until: Option<Timestamp>,
    pub result: Option<serde_json::Value>,
    pub in_maintenance: bool,
    pub started_at: Option<Timestamp>,
    pub finished_at: Option<Timestamp>,
    pub exported_at: Option<Timestamp>,
    pub user_id: Option<i64>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct MonitorTlsState {
    pub id: i64,
    pub monitor_id: Uuid,
    pub checked_at: Timestamp,
    pub expires_at: Option<Timestamp>,
    pub state: String,
    pub notified_thresholds: Json<Vec<i64>>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct MonitorDomainState {
    pub id: i64,
    pub domain: String,
    pub source: Option<String>,
    pub checked_at: Option<Timestamp>,
    pub expires_at: Option<Timestamp>,
    pub last_reliable_expires_at: Option<Timestamp>,
    pub last_reliable_at: Option<Timestamp>,
    pub state: String,
    pub last_error: Option<String>,
    pub next_check_at: Timestamp,
    pub notified_thresholds: Json<Vec<String>>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
