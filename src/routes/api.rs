use laravel::http::middleware::{LimitBody, Throttle};
use laravel::prelude::*;

use crate::http::handlers::collected_events;

pub fn routes(route: &mut Router) {
    route
        .post("/v1/collect", collected_events::store)
        .middleware(LimitBody::bytes(16 * 1024))
        .middleware(Throttle::per_minute(600).bucket("collect"));
}
