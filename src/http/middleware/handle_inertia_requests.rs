use laravel::inertia::{self, Props, props};
use laravel::prelude::*;
use serde_json::json;

use crate::models::{Site, User};
use crate::services::geoip::GeoIp;

pub struct HandleInertiaRequests;

impl inertia::Middleware for HandleInertiaRequests {
    async fn share(&self, request: &Request) -> laravel::Result<Props> {
        let user: Option<User> = request.user().await?;

        let sites = match &user {
            Some(user) => {
                Site::query()
                    .filter(Site::user_id.eq(user.id))
                    .order_by(Site::name)
                    .order_by(Site::id)
                    .get()
                    .await?
            }
            None => Vec::new(),
        };

        let sites: Vec<_> = sites
            .iter()
            .map(|site| json!({ "id": site.id, "name": site.name, "domain": site.domain }))
            .collect();

        Ok(props! {
            name => laravel::config().app.name.clone(),
            version => env!("CARGO_PKG_VERSION"),
            auth => json!({
                "user": user.as_ref().map(|user| json!({ "id": user.id, "name": user.name, "email": user.email, "isAdmin": user.is_admin })),
            }),
            sites => sites,
            status => request.session().ok().and_then(|session| session.get::<String>("status")),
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
