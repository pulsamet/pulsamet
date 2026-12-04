use laravel::http::middleware::{LimitBody, Throttle};
use laravel::prelude::*;

use crate::http::handlers::{collected_events, server_events};

/// `/v1/p` est l'adresse par défaut du script : un nom neutre, que les listes de filtres des
/// bloqueurs ne visent pas comme `/collect`. `/v1/collect` reste acceptée pour les scripts en cache.
const COLLECT_PATHS: [&str; 2] = ["/v1/p", "/v1/collect"];

pub fn routes(route: &mut Router) {
    for path in COLLECT_PATHS {
        route
            .post(path, collected_events::store)
            .middleware(LimitBody::bytes(16 * 1024))
            .middleware(Throttle::per_minute(600).bucket("collect"));
    }

    // Un backend envoie tout depuis une seule IP : sa limite est bien plus haute que celle d'un navigateur.
    route
        .post("/v1/events", server_events::store)
        .middleware(LimitBody::bytes(16 * 1024))
        .middleware(Throttle::per_minute(6000).bucket("server-events"));
}
