use laravel::auth::Authenticate;
use laravel::http::middleware::{LimitBody, LimitUploads, Throttle};
use laravel::prelude::*;

use crate::http::guards::ApiTokens;
use crate::http::handlers::api::{
    maintenance_windows, monitor_imports, monitor_notification_channels as channels, monitors, site_monitors,
    status_pages,
};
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

    route
        .middleware(Authenticate::via::<ApiTokens>())
        .middleware(Throttle::per_minute(300).bucket("monitoring-api"))
        .middleware(LimitBody::bytes(256 * 1024))
        .group(|route| {
            route.get("/v1/monitors", monitors::index);
            route.post("/v1/monitors", monitors::store);
            route.get("/v1/monitors/{monitor}", monitors::show);
            route.put("/v1/monitors/{monitor}", monitors::update);
            route.patch("/v1/monitors/{monitor}", monitors::update);
            route.delete("/v1/monitors/{monitor}", monitors::destroy);
            route.post("/v1/monitors/{monitor}/test", monitors::test::store);
            route.post("/v1/monitors/{monitor}/pause", monitors::pause::store);
            route.post("/v1/monitors/{monitor}/resume", monitors::resume::store);
            route.get("/v1/monitors/{monitor}/stats", monitors::stats::show);
            route.get("/v1/monitors/{monitor}/checks", monitors::checks::index);
            route.get("/v1/monitors/{monitor}/incidents", monitors::incidents::index);
            route.get(
                "/v1/monitors/{monitor}/incidents/{incident}/impact",
                monitors::impact::show,
            );

            route.post("/v1/sites/{site}/monitors/pause", site_monitors::pause::store);
            route.post("/v1/sites/{site}/monitors/resume", site_monitors::resume::store);

            route.get("/v1/status-pages", status_pages::index);
            route.post("/v1/status-pages", status_pages::store);
            route.get("/v1/status-pages/{status_page}", status_pages::show);
            route.put("/v1/status-pages/{status_page}", status_pages::update);
            route.delete("/v1/status-pages/{status_page}", status_pages::destroy);

            route.get("/v1/maintenance-windows", maintenance_windows::index);
            route.post("/v1/maintenance-windows", maintenance_windows::store);
            route.get(
                "/v1/maintenance-windows/{maintenance_window}",
                maintenance_windows::show,
            );
            route.put(
                "/v1/maintenance-windows/{maintenance_window}",
                maintenance_windows::update,
            );
            route.delete(
                "/v1/maintenance-windows/{maintenance_window}",
                maintenance_windows::destroy,
            );

            route.get("/v1/monitor-notification-channels", channels::index);
            route.post("/v1/monitor-notification-channels", channels::store);
            route.get(
                "/v1/monitor-notification-channels/{notification_channel}",
                channels::show,
            );
            route.put(
                "/v1/monitor-notification-channels/{notification_channel}",
                channels::update,
            );
            route.delete(
                "/v1/monitor-notification-channels/{notification_channel}",
                channels::destroy,
            );
            route.post(
                "/v1/monitor-notification-channels/{notification_channel}/test",
                channels::test::store,
            );

            route
                .post("/v1/monitor-imports", monitor_imports::store)
                .middleware(LimitUploads::megabytes(64));
            route.get("/v1/monitor-imports/{import_batch}", monitor_imports::show);
            route.post(
                "/v1/monitor-imports/{import_batch}/confirm",
                monitor_imports::confirmation::store,
            );
            route.post(
                "/v1/monitor-imports/{import_batch}/rollback",
                monitor_imports::rollback::store,
            );
        });
}
