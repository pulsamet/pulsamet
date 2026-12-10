//! Intégration Cloudflare en lecture seule : test, connexion, synchronisation et état public.
//! La logique pure (requêtes, conversion, stockage) vit dans le crate `pulsamet-cloudflare`.

pub mod api;
pub mod connection;
pub mod incident;
pub mod latency;
pub mod state;
pub mod stats;
pub mod sync;

pub use state::{IntegrationState, state};
pub use sync::{purge_expired, request_sync, sync_due};
