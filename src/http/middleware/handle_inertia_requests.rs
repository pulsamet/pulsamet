use laravel::inertia::{self, Props, props};
use laravel::prelude::*;
use serde_json::json;

use crate::http::dashboard;
use crate::models::User;
use crate::services::geoip::GeoIp;
use crate::updates;

pub struct HandleInertiaRequests;

impl inertia::Middleware for HandleInertiaRequests {
    async fn share(&self, request: &Request) -> laravel::Result<Props> {
        let user: Option<User> = request.user().await?;

        let sites = match &user {
            Some(user) => user.visible_sites().await?,
            None => Vec::new(),
        };

        let health = dashboard::monitoring_health(sites.iter().map(|(site, _)| site.id).collect()).await?;

        let sites: Vec<_> = sites
            .iter()
            .map(|(site, can_manage)| {
                let monitoring = health.get(&site.id).map(|down| if *down { "down" } else { "up" });

                json!({ "id": site.id, "name": site.name, "domain": site.domain, "canManage": can_manage, "monitoring": monitoring })
            })
            .collect();

        let available_version = match &user {
            Some(user) if user.is_admin => updates::available().await?.map(|release| release.version),
            _ => None,
        };

        Ok(props! {
            name => laravel::config().app.name.clone(),
            version => env!("CARGO_PKG_VERSION"),
            availableVersion => available_version,
            auth => json!({
                "user": user.as_ref().map(|user| json!({ "id": user.id, "name": user.name, "email": user.email, "isAdmin": user.is_admin })),
            }),
            sites => sites,
            status => request.session().ok().and_then(|session| session.get::<String>("status")),
            error => request.session().ok().and_then(|session| session.get::<String>("error")),
            geoipAttribution => laravel::resolve::<GeoIp>().await?.requires_attribution(),
        })
    }

    fn configure(&self, config: inertia::Config) -> inertia::Config {
        // Web Crypto only exists in secure contexts: over plain HTTP every navigation would fail.
        config.encrypt_history(laravel::config().app.url.starts_with("https://"))
    }

    fn error_page(&self) -> Option<&str> {
        Some("Error")
    }
}
