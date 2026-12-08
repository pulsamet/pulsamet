use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::ssrf::NetworkPolicy;

/// Ce qu'une vérification doit contacter, avec les réglages propres au protocole.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Target {
    Http(HttpTarget),
    Tcp { host: String, port: u16 },
    Icmp { host: String },
    Dns(DnsTarget),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum Method {
    Get,
    Head,
    Post,
    Put,
    Patch,
    Delete,
}

impl Method {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Get => "GET",
            Self::Head => "HEAD",
            Self::Post => "POST",
            Self::Put => "PUT",
            Self::Patch => "PATCH",
            Self::Delete => "DELETE",
        }
    }

    /// Les méthodes qui peuvent modifier des données chez la cible : l'interface prévient avant de les activer.
    pub fn may_change_data(self) -> bool {
        matches!(self, Self::Post | Self::Put | Self::Patch | Self::Delete)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HttpTarget {
    pub url: String,
    pub method: Method,
    #[serde(default)]
    pub headers: Vec<(String, String)>,
    /// Corps JSON envoyé tel quel, déjà validé.
    #[serde(default)]
    pub body: Option<String>,
    #[serde(default)]
    pub auth: Auth,
    /// Plages de codes acceptés, bornes incluses.
    pub expected_status: Vec<(u16, u16)>,
    #[serde(default)]
    pub content: Option<ContentMatch>,
    #[serde(default)]
    pub assertions: Vec<JsonAssertion>,
    pub max_redirects: u8,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "snake_case")]
pub enum Auth {
    #[default]
    None,
    Basic {
        username: String,
        password: String,
    },
    Bearer {
        token: String,
    },
    ApiKey {
        header: String,
        value: String,
    },
    /// Valeur complète de l'en-tête `Authorization`.
    Custom {
        value: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContentMatch {
    pub mode: ContentMode,
    /// Texte littéral, sensible à la casse.
    pub text: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ContentMode {
    Present,
    Absent,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct JsonAssertion {
    /// Chemin JSONPath (`$.data[0].status`) ou JSON Pointer (`/data/0/status`).
    pub path: String,
    pub operator: AssertionOperator,
    #[serde(default)]
    pub value: Option<serde_json::Value>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AssertionOperator {
    Exists,
    NotExists,
    Equals,
    NotEquals,
    GreaterThan,
    GreaterOrEqual,
    LessThan,
    LessOrEqual,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DnsTarget {
    pub name: String,
    pub record_type: RecordType,
    /// Valeur attendue parmi les enregistrements, comparée sans tenir compte de la casse ni du point final.
    #[serde(default)]
    pub expected: Option<String>,
    /// Résolveur explicite, sinon celui du système.
    #[serde(default)]
    pub resolver: Option<std::net::SocketAddr>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum RecordType {
    A,
    Aaaa,
    Cname,
    Mx,
    Txt,
    Ns,
}

impl RecordType {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::A => "A",
            Self::Aaaa => "AAAA",
            Self::Cname => "CNAME",
            Self::Mx => "MX",
            Self::Txt => "TXT",
            Self::Ns => "NS",
        }
    }
}

/// Limites communes à tous les adaptateurs.
#[derive(Debug, Clone)]
pub struct ProbeOptions {
    /// Durée totale d'une tentative, résolution DNS comprise.
    pub timeout: Duration,
    pub policy: NetworkPolicy,
    /// Taille maximale du corps lu, après décompression.
    pub max_body_bytes: usize,
}

impl ProbeOptions {
    pub const DEFAULT_MAX_BODY_BYTES: usize = 1024 * 1024;

    pub fn new(timeout: Duration, policy: NetworkPolicy) -> Self {
        Self {
            timeout,
            policy,
            max_body_bytes: Self::DEFAULT_MAX_BODY_BYTES,
        }
    }
}
