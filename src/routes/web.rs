use laravel::auth::{Authenticate, RedirectIfAuthenticated};
use laravel::http::middleware::{LimitUploads, Throttle, ValidateSignature};
use laravel::prelude::*;
use laravel::routing::{Action, resource};

use crate::http::handlers::{
    api_token, backups, changelog, documentation, invitations, maintenance_windows, monitor_channels, monitor_imports,
    monitors, password_reset_links, password_resets, registrations, sessions, setup, sites, status, status_pages,
    usage, users,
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
        route.get(
            "/monitors/{monitor}/incidents/{incident}/impact",
            monitors::impact::show,
        );

        route.post("/api-token", api_token::store);
        route.delete("/api-token", api_token::destroy);
        route.get("/monitor-channels", monitor_channels::index);
        route.post("/monitor-channels", monitor_channels::store);
        route.put("/monitor-channels/{notification_channel}", monitor_channels::update);
        route.delete("/monitor-channels/{notification_channel}", monitor_channels::destroy);
        route.post(
            "/monitor-channels/{notification_channel}/test",
            monitor_channels::test::store,
        );
        route.get("/maintenance-windows", maintenance_windows::index);
        route.post("/maintenance-windows", maintenance_windows::store);
        route.put("/maintenance-windows/{maintenance_window}", maintenance_windows::update);
        route.delete(
            "/maintenance-windows/{maintenance_window}",
            maintenance_windows::destroy,
        );
        route.get("/monitor-imports", monitor_imports::index);
        route
            .post("/monitor-imports", monitor_imports::store)
            .middleware(LimitUploads::megabytes(64));
        route.get("/monitor-imports/{import_batch}", monitor_imports::show);
        route.post(
            "/monitor-imports/{import_batch}/confirmation",
            monitor_imports::confirmation::store,
        );
        route.post(
            "/monitor-imports/{import_batch}/rollback",
            monitor_imports::rollback::store,
        );
        route.get("/monitor-imports/{import_batch}/report", monitor_imports::report::show);
        route.get("/status-pages", status_pages::index);
        route.get("/status-pages/create", status_pages::create);
        route.post("/status-pages", status_pages::store);
        route.get("/status-pages/{status_page}", status_pages::show);
        route.get("/status-pages/{status_page}/edit", status_pages::edit);
        route.put("/status-pages/{status_page}", status_pages::update);
        route.delete("/status-pages/{status_page}", status_pages::destroy);
        route.post(
            "/status-pages/{status_page}/announcements",
            status_pages::announcements::store,
        );
        route.put(
            "/status-pages/{status_page}/announcements/{announcement}",
            status_pages::announcements::update,
        );
        route.delete(
            "/status-pages/{status_page}/announcements/{announcement}",
            status_pages::announcements::destroy,
        );

        route.get("/usage", usage::show);
        route.get("/changelog", changelog::show);
        route.get("/docs", documentation::index);
        route.get("/docs/{status_page}", documentation::show);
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
        route.get("/sites/{site}/cloudflare", sites::cloudflare::show);
        route.post("/sites/{site}/monitor-pause", sites::monitor_pause::store);
        route.delete("/sites/{site}/monitor-pause", sites::monitor_pause::destroy);
        route.post("/sites/{site}/server-key", sites::server_key::store);
        route.delete("/sites/{site}/server-key", sites::server_key::destroy);
        route.post("/sites/{site}/cloudflare-check", sites::cloudflare_check::store);
        route.post(
            "/sites/{site}/cloudflare-connection",
            sites::cloudflare_connection::store,
        );
        route.put(
            "/sites/{site}/cloudflare-connection",
            sites::cloudflare_connection::update,
        );
        route.delete(
            "/sites/{site}/cloudflare-connection",
            sites::cloudflare_connection::destroy,
        );
        route.post("/sites/{site}/cloudflare-sync", sites::cloudflare_sync::store);
        route.delete("/sites/{site}/cloudflare-history", sites::cloudflare_history::destroy);
        route.get("/sites/{site}/sessions/{session}", sites::sessions::show);
        route.delete("/sites/{site}/instant-sessions", sites::instant_sessions::destroy);
    });

    route
        .get("/status/{status_page}", status::show)
        .middleware(Throttle::per_minute(120).bucket("status-page"));

    route.fallback(async || laravel::abort(404));
}
