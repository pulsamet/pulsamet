use laravel::config::mail::MailerConfig;
use laravel::foundation::ApplicationBuilder;
use laravel::time::ToSpan;
use laravel::{Application, inertia, model};

use crate::config::pulsamet::Pulsamet;
use crate::config::smtp::Smtp;
use crate::http::middleware::{HandleInertiaRequests, redirect_to_setup};
use crate::models::User;
use crate::monitoring;
use crate::routes;
use crate::services::smtp::SmtpTransport;

laravel::db::migrations!(fn migrations = "database/migrations");

pub fn configure() -> ApplicationBuilder {
    Application::configure()
        .with_migrations(migrations())
        .with_schema(laravel::db::schema!("database/schema"))
        .with_config(|config, _| {
            config.mail.add_mailer("smtp", MailerConfig::custom("smtp"));
        })
        .with_services(|app| {
            app.mail().extend("smtp", async |app, _mailer| {
                SmtpTransport::new(app.config().section::<Smtp>())
            });
        })
        .with_auth(|auth, _| {
            auth.session::<model::Users<User>>();
        })
        .with_ticks(|ticks, _| {
            ticks
                .every(30.seconds(), monitoring::record_current_host)
                .name("record-process-usage")
                .immediately();
        })
        .with_routing(|routing, _| {
            routing
                .web(routes::web::routes)
                .api(routes::api::routes)
                .channels(routes::channels::routes)
                .health("/up");
        })
        .with_middleware(|middleware, config| {
            let proxies = config.section::<Pulsamet>().trusted_proxies();
            if !proxies.is_empty() {
                middleware.trust_proxies(proxies);
            }

            middleware.web(|web| {
                web.append(inertia::middleware(HandleInertiaRequests))
                    .append(redirect_to_setup);
            });
        })
}

pub fn create() -> Application {
    configure().create()
}
