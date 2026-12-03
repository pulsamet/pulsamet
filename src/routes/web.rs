use laravel::auth::{Authenticate, RedirectIfAuthenticated};
use laravel::http::middleware::Throttle;
use laravel::prelude::*;
use laravel::routing::resource;

use crate::http::handlers::{password_reset_links, password_resets, registrations, sessions, setup, sites, usage};

pub fn routes(route: &mut Router) {
    route.redirect("/", "/sites");

    route.get("/setup", setup::show);
    route.post("/setup", setup::store);

    route.middleware(RedirectIfAuthenticated).group(|route| {
        route.get("/login", sessions::create);
        route.post("/login", sessions::store);

        route.get("/register", registrations::create);
        route.post("/register", registrations::store);

        route.get("/forgot-password", password_reset_links::create);
        route
            .post("/forgot-password", password_reset_links::store)
            .middleware(Throttle::per_minute(5).bucket("forgot-password"));

        route.get("/reset-password/{token}", password_resets::create);
        route.post("/reset-password", password_resets::store);
    });

    route.middleware(Authenticate).group(|route| {
        route.post("/logout", sessions::destroy);

        resource!(sites);

        route.get("/usage", usage::show);
        route.get("/sites/{site}/overview", sites::overview::show);
        route.get("/sites/{site}/realtime", sites::realtime::show);
        route.get("/sites/{site}/pages", sites::pages::show);
        route.get("/sites/{site}/acquisition", sites::acquisition::show);
        route.get("/sites/{site}/audience", sites::audience::show);
        route.get("/sites/{site}/events", sites::events::show);
        route.get("/sites/{site}/sessions", sites::sessions::index);
        route.get("/sites/{site}/sessions/{session}", sites::sessions::show);
        route.delete("/sites/{site}/instant-sessions", sites::instant_sessions::destroy);
    });

    route.fallback(async || laravel::abort(404));
}
