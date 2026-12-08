use laravel::auth::{Authenticate, RedirectIfAuthenticated};
use laravel::http::middleware::{Throttle, ValidateSignature};
use laravel::prelude::*;
use laravel::routing::{Action, resource};

use crate::http::handlers::{
    backups, changelog, documentation, invitations, maintenance_windows, monitor_channels, monitors, status,
    status_pages, password_reset_links, password_resets, registrations, sessions,
    setup, sites, usage, users,
};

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

    route
        .get("/invitations/{user}", invitations::show)
        .middleware(ValidateSignature);
    route
        .put("/invitations/{user}", invitations::update)
        .middleware(ValidateSignature);

    route.middleware(Authenticate).group(|route| {
        route.post("/logout", sessions::destroy);

        resource!(sites);
        resource!(users).except([Action::Show]);
        route.post("/users/{user}/invitation", users::invitation::store);

        resource!(monitors);
        route.get("/monitors/{monitor}/checks", monitors::checks::index);
        route.post("/monitors/{monitor}/pause", monitors::pause::store);
        route.delete("/monitors/{monitor}/pause", monitors::pause::destroy);
        route.post("/monitors/{monitor}/tests", monitors::tests::store);
        route.get("/monitors/{monitor}/tests/{test}", monitors::tests::show);
        route.get("/monitors/{monitor}/incidents/{incident}/impact", monitors::impact::show);

        route.get("/monitor-channels", monitor_channels::index);
        route.post("/monitor-channels", monitor_channels::store);
        route.put("/monitor-channels/{channel}", monitor_channels::update);
        route.delete("/monitor-channels/{channel}", monitor_channels::destroy);
        route.post("/monitor-channels/{channel}/test", monitor_channels::test::store);
        route.get("/maintenance-windows", maintenance_windows::index);
        route.post("/maintenance-windows", maintenance_windows::store);
        route.put("/maintenance-windows/{window}", maintenance_windows::update);
        route.delete("/maintenance-windows/{window}", maintenance_windows::destroy);
        route.get("/status-pages", status_pages::index);
        route.get("/status-pages/create", status_pages::create);
        route.post("/status-pages", status_pages::store);
        route.get("/status-pages/{page}", status_pages::show);
        route.get("/status-pages/{page}/edit", status_pages::edit);
        route.put("/status-pages/{page}", status_pages::update);
        route.delete("/status-pages/{page}", status_pages::destroy);
        route.post("/status-pages/{page}/announcements", status_pages::announcements::store);
        route.put("/status-pages/{page}/announcements/{announcement}", status_pages::announcements::update);
        route.delete("/status-pages/{page}/announcements/{announcement}", status_pages::announcements::destroy);

        route.get("/usage", usage::show);
        route.get("/changelog", changelog::show);
        route.get("/docs", documentation::index);
        route.get("/docs/{page}", documentation::show);
        route.get("/backups", backups::index);
        route.post("/backups", backups::store);
        route.put("/backups/schedule", backups::schedule::update);
        route.delete("/backups/{backup}", backups::destroy);
        route.post("/backups/{backup}/restoration", backups::restoration::store);
        route.get("/sites/{site}/overview", sites::overview::show);
        route.get("/sites/{site}/realtime", sites::realtime::show);
        route.get("/sites/{site}/pages", sites::pages::show);
        route.get("/sites/{site}/acquisition", sites::acquisition::show);
        route.get("/sites/{site}/audience", sites::audience::show);
        route.get("/sites/{site}/events", sites::events::show);
        route.get("/sites/{site}/sessions", sites::sessions::index);
        route.get("/sites/{site}/bots", sites::bots::show);
        route.post("/sites/{site}/server-key", sites::server_key::store);
        route.delete("/sites/{site}/server-key", sites::server_key::destroy);
        route.get("/sites/{site}/sessions/{session}", sites::sessions::show);
        route.delete("/sites/{site}/instant-sessions", sites::instant_sessions::destroy);
    });

    route
        .get("/status/{page}", status::show)
        .middleware(Throttle::per_minute(120).bucket("status-page"));

    route.fallback(async || laravel::abort(404));
}
