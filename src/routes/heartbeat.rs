use laravel::http::middleware::Throttle;
use laravel::prelude::*;

use crate::http::handlers::heartbeats;

/// Une tâche planifiée appelle cette adresse en fin d'exécution, souvent avec `curl` : GET ou POST,
/// sans session ni jeton CSRF, et sans le préfixe `/api` des routes d'API.
pub fn routes(route: &mut Router) {
    route
        .get("/heartbeat/{token}", heartbeats::store)
        .middleware(Throttle::per_minute(120).bucket("heartbeat"));
    route
        .post("/heartbeat/{token}", heartbeats::store)
        .middleware(Throttle::per_minute(120).bucket("heartbeat"));
}
