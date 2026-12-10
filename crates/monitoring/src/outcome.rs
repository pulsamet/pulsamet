use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Up,
    Down,
    /// Résultat non concluant : erreur interne, sonde sans permission, contenu indéterminé.
    #[default]
    Unknown,
}

impl Status {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Up => "up",
            Self::Down => "down",
            Self::Unknown => "unknown",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCategory {
    Dns,
    DnsNxDomain,
    DnsServFail,
    DnsMismatch,
    ConnectionRefused,
    Connection,
    Timeout,
    Tls,
    UnexpectedStatus,
    ContentMismatch,
    ContentUndetermined,
    AssertionFailed,
    AssertionUndetermined,
    IcmpUnreachable,
    ForbiddenRedirect,
    ForbiddenTarget,
    ProbeUnavailable,
    HeartbeatMissed,
    Internal,
}

impl ErrorCategory {
    const ALL: [Self; 19] = [
        Self::Dns,
        Self::DnsNxDomain,
        Self::DnsServFail,
        Self::DnsMismatch,
        Self::ConnectionRefused,
        Self::Connection,
        Self::Timeout,
        Self::Tls,
        Self::UnexpectedStatus,
        Self::ContentMismatch,
        Self::ContentUndetermined,
        Self::AssertionFailed,
        Self::AssertionUndetermined,
        Self::IcmpUnreachable,
        Self::ForbiddenRedirect,
        Self::ForbiddenTarget,
        Self::ProbeUnavailable,
        Self::HeartbeatMissed,
        Self::Internal,
    ];

    /// Relit la valeur stockée par `as_str` (qui diffère du nom serde pour NXDOMAIN et SERVFAIL).
    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|category| category.as_str() == value)
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Dns => "dns",
            Self::DnsNxDomain => "dns_nxdomain",
            Self::DnsServFail => "dns_servfail",
            Self::DnsMismatch => "dns_mismatch",
            Self::ConnectionRefused => "connection_refused",
            Self::Connection => "connection",
            Self::Timeout => "timeout",
            Self::Tls => "tls",
            Self::UnexpectedStatus => "unexpected_status",
            Self::ContentMismatch => "content_mismatch",
            Self::ContentUndetermined => "content_undetermined",
            Self::AssertionFailed => "assertion_failed",
            Self::AssertionUndetermined => "assertion_undetermined",
            Self::IcmpUnreachable => "icmp_unreachable",
            Self::ForbiddenRedirect => "forbidden_redirect",
            Self::ForbiddenTarget => "forbidden_target",
            Self::ProbeUnavailable => "probe_unavailable",
            Self::HeartbeatMissed => "heartbeat_missed",
            Self::Internal => "internal",
        }
    }

    /// Libellé court en français, sûr pour les notifications et les pages publiques.
    pub fn label(self) -> &'static str {
        match self {
            Self::Dns => "Erreur DNS",
            Self::DnsNxDomain => "Domaine inexistant (NXDOMAIN)",
            Self::DnsServFail => "Échec du serveur DNS (SERVFAIL)",
            Self::DnsMismatch => "Réponse DNS non conforme",
            Self::ConnectionRefused => "Connexion refusée",
            Self::Connection => "Erreur de connexion",
            Self::Timeout => "Délai dépassé",
            Self::Tls => "Erreur TLS",
            Self::UnexpectedStatus => "Code HTTP inattendu",
            Self::ContentMismatch => "Contenu non conforme",
            Self::ContentUndetermined => "Contenu indéterminé",
            Self::AssertionFailed => "Assertion JSON échouée",
            Self::AssertionUndetermined => "Assertion JSON indéterminée",
            Self::IcmpUnreachable => "Hôte injoignable (ICMP)",
            Self::ForbiddenRedirect => "Redirection interdite",
            Self::ForbiddenTarget => "Cible interdite",
            Self::ProbeUnavailable => "Capacité de sonde indisponible",
            Self::HeartbeatMissed => "Signal de la tâche manquant",
            Self::Internal => "Erreur interne",
        }
    }

    /// Une erreur qui ne prouve rien sur la cible : le résultat reste inconnu.
    pub fn is_inconclusive(self) -> bool {
        matches!(
            self,
            Self::ContentUndetermined | Self::AssertionUndetermined | Self::ProbeUnavailable | Self::Internal
        )
    }
}

/// Résultat normalisé d'une tentative, quel que soit le protocole.
///
/// `detail` est un diagnostic court et expurgé : jamais de corps de réponse, d'en-tête ni de secret.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct CheckResult {
    pub status: Status,
    /// Mesure principale : en-têtes finaux (HTTP), RTT (ICMP), connexion (TCP), requête (DNS).
    pub latency_ms: Option<u32>,
    /// Durée totale de la tentative, lecture du corps comprise.
    pub total_duration_ms: Option<u32>,
    pub status_code: Option<u16>,
    pub error: Option<ErrorCategory>,
    pub detail: Option<String>,
    pub content_match: Option<bool>,
    pub assertion_passed: Option<bool>,
    /// Fin de validité du certificat présenté, en secondes Unix (HTTPS uniquement).
    pub tls_not_after: Option<i64>,
    #[serde(default)]
    pub dns_records: Vec<String>,
    /// La réponse porte la signature de Cloudflare : une page en cache peut masquer une panne de l'origine.
    #[serde(default)]
    pub behind_cloudflare: bool,
}

impl CheckResult {
    pub fn up(latency_ms: u32) -> Self {
        Self {
            status: Status::Up,
            latency_ms: Some(latency_ms),
            total_duration_ms: Some(latency_ms),
            ..Self::default()
        }
    }

    /// Un échec : `Down`, ou `Unknown` si la catégorie ne permet pas de conclure.
    pub fn failed(error: ErrorCategory, detail: impl Into<String>) -> Self {
        let status = if error.is_inconclusive() {
            Status::Unknown
        } else {
            Status::Down
        };

        Self {
            status,
            error: Some(error),
            detail: Some(bounded(detail.into())),
            ..Self::default()
        }
    }
}

/// Détail d'une erreur TLS dont la cause est un certificat périmé.
pub const EXPIRED_CERTIFICATE: &str = "Certificat expiré";

const MAX_DETAIL_CHARS: usize = 200;

fn bounded(detail: String) -> String {
    if detail.chars().count() <= MAX_DETAIL_CHARS {
        return detail;
    }

    detail.chars().take(MAX_DETAIL_CHARS).collect()
}
