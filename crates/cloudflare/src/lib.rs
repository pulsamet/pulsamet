//! Intégration Cloudflare en lecture seule : requêtes GraphQL, conversion des réponses et
//! stockage des métriques. Aucun appel réseau ici : l'application envoie les requêtes.

pub mod capabilities;
pub mod error;
pub mod fields;
pub mod hosts;
pub mod query;
pub mod response;
pub mod store;

pub use capabilities::{Availability, Capabilities, DatasetSettings, MetricAvailability, SecurityMode, TimeDimension};
pub use error::{Failure, sanitize};
pub use hosts::{HostScope, in_zone};
pub use query::{
    Alias, Dataset, GRAPHQL_URL, HttpQuery, Request, SecurityQuery, Window, ZONES_URL, floor_to, http_request,
    parse_rfc3339, rfc3339, security_request, settings_request,
};
pub use response::{MetricRow, Parsed, SecurityParsed, parse_http, parse_security};
pub use store::{
    Bounds, OriginLatency, Point, Total, bounds, delete_metrics_before, delete_site_metrics, insert_metrics, migrate,
    origin_latency, series, totals,
};
