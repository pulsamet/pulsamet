use laravel::config::mail::MailerConfig;
use laravel::foundation::ApplicationBuilder;
use laravel::time::ToSpan;
use laravel::{Application, inertia, model};

use crate::config::pulsamet::Pulsamet;
use crate::config::smtp::Smtp;
use crate::http::middleware::{HandleInertiaRequests, cache_built_assets, redirect_to_setup};
use crate::ingestion;
use crate::models::User;
use crate::monitoring;
use crate::routes;
use crate::services::smtp::SmtpTransport;
use crate::usage;

laravel::db::migrations!(fn migrations = "database/migrations");

pub fn configure() -> ApplicationBuilder {
    Application::configure()
        .with_migrations(migrations())
        .with_schema(laravel::db::schema!("database/schema"))
        .with_config(|config, _| {
            config.mail.add_mailer("smtp", MailerConfig::custom("smtp"));
        })
        .with_errors(|errors, _| {
            errors.dont_flash(["token"]);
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
                .every(30.seconds(), usage::record_current_host)
                .name("record-process-usage")
                .immediately();

            // Dans le serveur plutôt que le planificateur : celui-ci n'a plus de tâche à la seconde
            // et son processus `schedule:run` s'arrête aussitôt ses tâches de la minute faites.
            ticks
                .every(1.seconds(), ingestion::flush_buffer)
                .name("events-flush")
                .when(|host| host.is_server())
                .run_on_shutdown();

            ticks
                .every(1.seconds(), monitoring::dispatch)
                .name("monitoring-dispatch")
                .when(|host| host.is_worker());
            ticks
                .every(5.seconds(), monitoring::export_checks)
                .name("monitoring-export")
                .when(|host| host.is_worker())
                .run_on_shutdown();
            ticks
                .every(5.seconds(), monitoring::notify)
                .name("monitoring-notify")
                .when(|host| host.is_worker());
        })
        .with_routing(|routing, _| {
            routing
                .web(routes::web::routes)
                .api(routes::api::routes)
                .channels(routes::channels::routes)
                .routes(routes::heartbeat::routes)
                .health("/up");
        })
        .with_middleware(|middleware, config| {
            middleware.append(cache_built_assets);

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
