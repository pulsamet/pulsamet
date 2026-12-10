//! Intégration Cloudflare en lecture seule : requêtes GraphQL, conversion des réponses et
//! stockage des métriques. Aucun appel réseau ici : l'application envoie les requêtes.

pub mod capabilities;
pub mod error;
pub mod fields;
pub mod hosts;
pub mod query;
pub mod response;
pub mod store;

pub use capabilities::{Availability, Capabilities, MetricAvailability, SecurityMode};
pub use error::Failure;
pub use hosts::HostScope;
pub use query::{
    Alias, Dataset, GRAPHQL_URL, Request, Window, ZONES_URL, ceil_to, floor_to, http_request, security_request,
    settings_request,
};
pub use response::{MetricRow, parse_http, parse_security};
pub use store::{
    OriginLatency, Point, Total, bounds, delete_metrics_before, delete_site_metrics, insert_metrics, migrate,
    origin_latency, series, series_in_windows, series_many, totals, value,
};
