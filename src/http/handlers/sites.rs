use std::collections::HashSet;

use laravel::auth::Authenticated;
use laravel::config::Section;
use laravel::db::{self, Json};
use laravel::inertia::{self, Page, props};
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::{Field, Message, RuleError, ValidationRule};
use serde_json::json;

use crate::config::monitoring::Monitoring;
use crate::http::handlers::monitors::default_channels;
use crate::jobs::DeleteSiteEvents;
use crate::models::{MonitorPolicy, Site, SitePolicy, User};
use crate::monitoring::form::{self, MonitorInput};

pub mod acquisition;
pub mod audience;
pub mod bots;
pub mod checklist;
pub mod cloudflare;
pub mod cloudflare_check;
pub mod cloudflare_connection;
pub mod cloudflare_history;
pub mod cloudflare_sync;
pub mod events;
pub mod instant_sessions;
pub mod monitor_pause;
pub mod overview;
pub mod pages;
pub mod realtime;
pub mod server_key;
pub mod sessions;

#[laravel::input]
#[validate(authenticated)]
pub struct SiteInput {
    #[validate(required, max_length(255))]
    name: String,
    #[transform(lowercase)]
    #[validate(required, Hostname)]
    domain: String,
    #[validate(EachLine::new(50, is_domain_pattern, "Le domaine « :line » n'est pas valide."))]
    additional_domains: Option<String>,
    #[validate(required, timezone)]
    timezone: String,
    #[validate(EachLine::new(
        100,
        is_path_pattern,
        "Le motif « :line » doit commencer par / et ne pas contenir d'espace."
    ))]
    excluded_paths: Option<String>,
    #[validate(EachLine::new(
        50,
        is_event_name,
        "Le nom d'événement « :line » est trop long (255 caractères maximum)."
    ))]
    engagement_events: Option<String>,
    #[serde(default)]
    monitor: bool,
}

impl SiteInput {
    fn additional_domains(&self) -> Vec<String> {
        let domains = lines(self.additional_domains.as_deref())
            .into_iter()
            .map(|domain| domain.to_lowercase())
            .filter(|domain| *domain != self.domain);

        distinct(domains)
    }

    fn excluded_paths(&self) -> Vec<String> {
        lines(self.excluded_paths.as_deref())
    }

    fn engagement_events(&self) -> Vec<String> {
        lines(self.engagement_events.as_deref())
    }
}

pub async fn index(Authenticated(user): Authenticated<User>) -> laravel::Result<Page> {
    let visible = user.visible_sites().await?;
    let manageable: Vec<&Site> = visible
        .iter()
        .filter(|(_, can_manage)| *can_manage)
        .map(|(site, _)| site)
        .collect();
    let mut checklists = checklist::for_sites(&manageable).await?.into_iter();

    let sites: Vec<_> = visible
        .iter()
        .map(|(site, can_manage)| {
            let checklist = can_manage.then(|| checklists.next()).flatten();
            summary(site, *can_manage, checklist)
        })
        .collect();

    Ok(inertia::render("Sites/Index", props! { sites }))
}

pub async fn create(Authenticated(user): Authenticated<User>) -> laravel::Result<Page> {
    user.authorize(SitePolicy::create, ()).await?;

    Ok(inertia::render(
        "Sites/Create",
        props! { site => json!({
            "name": "",
            "domain": "",
            "additionalDomains": "",
            "timezone": "UTC",
            "excludedPaths": "",
            "engagementEvents": "",
        }) },
    ))
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    settings: Section<Monitoring>,
    Valid(input): Valid<SiteInput>,
) -> laravel::Result<Redirect> {
    user.authorize(SitePolicy::create, ()).await?;

    let excluded_paths = Json(input.excluded_paths());
    let engagement_events = Json(input.engagement_events());

    let site = db::transaction(async |_| {
        let site = create!(Site {
            name: &input.name,
            domain: &input.domain,
            public_id: Site::new_public_id(),
            timezone: &input.timezone,
            excluded_paths: &excluded_paths,
            engagement_events: &engagement_events,
        })
        .await?;

        sync_domains(&site, &input.additional_domains()).await?;

        Ok(site)
    })
    .await?;

    let status = match input.monitor {
        true => match create_availability_monitor(&user, &site, &settings).await {
            Ok(()) => {
                "Le site a été créé, avec une surveillance de sa disponibilité. Installez le script ci-dessous pour commencer la collecte."
            }
            Err(_) => {
                "Le site a été créé, mais sa disponibilité n'a pas pu être surveillée. Vous pouvez ajouter un moniteur depuis Monitoring. Installez le script ci-dessous pour commencer la collecte."
            }
        },
        false => "Le site a été créé. Installez le script ci-dessous pour commencer la collecte.",
    };

    Ok(redirect!(edit, &site).with("status", status))
}

/// Le site existe déjà : un échec ici (cible refusée, droits) ne doit pas l'annuler.
async fn create_availability_monitor(user: &User, site: &Site, settings: &Monitoring) -> laravel::Result<()> {
    user.authorize(MonitorPolicy::create, Some(site.clone())).await?;

    let input = MonitorInput::http_defaults(
        site.name.clone(),
        site.id,
        format!("https://{}/", site.domain),
        default_channels().await?,
    );
    form::create(input, settings).await?;

    Ok(())
}

pub async fn show(Authenticated(user): Authenticated<User>, site: Site) -> laravel::Result<Redirect> {
    user.authorize(SitePolicy::view, &site).await?;

    Ok(redirect!(overview::show, &site))
}

pub async fn edit(Authenticated(user): Authenticated<User>, site: Site, request: Request) -> laravel::Result<Page> {
    user.authorize(SitePolicy::update, &site).await?;

    let additional_domains = site.allowed_hosts().await?.split_off(1).join("\n");
    let app_url = laravel::config().app.url.trim_end_matches('/').to_owned();
    let snippet = format!(
        "<script defer src=\"{app_url}/pulsamet.js\" data-site=\"{}\"></script>",
        site.public_id
    );

    let server_key = site.server_key_hint.as_ref().map(|hint| json!({ "hint": hint }));
    let new_server_key = request
        .session()
        .ok()
        .and_then(|session| session.get::<String>(server_key::NEW_KEY));
    let events_endpoint = format!("{app_url}/api/v1/events");
    let cloudflare = crate::cloudflare::state(site.id).await?;
    let cloudflare_check = request
        .session()
        .ok()
        .and_then(|session| session.get::<serde_json::Value>(cloudflare_check::REPORT));

    let checklist = checklist::for_sites(&[&site]).await?.pop();

    let site = json!({
        "id": site.id,
        "name": site.name,
        "domain": site.domain,
        "publicId": site.public_id,
        "timezone": site.timezone,
        "additionalDomains": additional_domains,
        "excludedPaths": site.excluded_paths.join("\n"),
        "engagementEvents": site.engagement_events.join("\n"),
        "lastEventAt": site.last_event_at,
    });

    Ok(inertia::render(
        "Sites/Edit",
        props! {
            site,
            snippet,
            serverKey => server_key,
            newServerKey => new_server_key,
            eventsEndpoint => events_endpoint,
            cloudflare,
            cloudflareCheck => cloudflare_check,
            checklist,
        },
    ))
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    mut site: Site,
    request: Request,
) -> laravel::Result<Redirect> {
    user.authorize(SitePolicy::update, &site).await?;

    let input: SiteInput = request.validate().await?;

    let excluded_paths = Json(input.excluded_paths());
    let engagement_events = Json(input.engagement_events());

    db::transaction(async |_| {
        update!(site {
            name: &input.name,
            domain: &input.domain,
            timezone: &input.timezone,
            excluded_paths,
            engagement_events,
        })
        .await?;

        sync_domains(&site, &input.additional_domains()).await
    })
    .await?;

    Ok(Redirect::back().with("status", "Les modifications ont été enregistrées."))
}

pub async fn destroy(Authenticated(user): Authenticated<User>, site: Site) -> laravel::Result<Redirect> {
    user.authorize(SitePolicy::delete, &site).await?;

    let site_id = site.id;
    db::transaction(async |_| {
        site.delete().await?;
        DeleteSiteEvents { site_id }.dispatch().await?;

        Ok(())
    })
    .await?;

    Ok(redirect!(index).with("status", "Le site a été supprimé."))
}

async fn sync_domains(site: &Site, domains: &[String]) -> laravel::Result<()> {
    site.domains().delete().await?;

    for domain in domains {
        create!(site.domains() { domain }).await?;
    }

    Ok(())
}

fn summary(site: &Site, can_manage: bool, checklist: Option<checklist::Checklist>) -> serde_json::Value {
    json!({
        "checklist": checklist.map(|checklist| json!({ "done": checklist.done(), "total": checklist.total() })),
        "id": site.id,
        "canManage": can_manage,
        "name": site.name,
        "domain": site.domain,
        "timezone": site.timezone,
        "lastEventAt": site.last_event_at,
    })
}

fn lines(text: Option<&str>) -> Vec<String> {
    let lines = text
        .unwrap_or_default()
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(str::to_owned);

    distinct(lines)
}

fn distinct(items: impl Iterator<Item = String>) -> Vec<String> {
    let mut seen = HashSet::new();

    items.filter(|item| seen.insert(item.clone())).collect()
}

fn is_hostname(value: &str) -> bool {
    value.len() <= 253
        && value.split('.').all(|label| {
            (1..=63).contains(&label.len())
                && label.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
                && !label.starts_with('-')
                && !label.ends_with('-')
        })
}

fn is_domain_pattern(value: &str) -> bool {
    is_hostname(value.strip_prefix("*.").unwrap_or(value))
}

fn is_path_pattern(value: &str) -> bool {
    value.starts_with('/') && value.len() <= 255 && !value.contains(char::is_whitespace)
}

fn is_event_name(value: &str) -> bool {
    value.chars().count() <= 255
}

struct Hostname;

impl ValidationRule for Hostname {
    async fn validate(&self, field: &Field<'_>) -> Result<(), RuleError> {
        match field.value.and_then(|value| value.as_str()) {
            Some(value) if is_hostname(value) => Ok(()),
            _ => Err(field.reject("Saisissez un nom de domaine sans schéma ni chemin, par exemple exemple.com.")),
        }
    }
}

struct EachLine {
    max_items: usize,
    is_valid: fn(&str) -> bool,
    message: &'static str,
}

impl EachLine {
    fn new(max_items: usize, is_valid: fn(&str) -> bool, message: &'static str) -> Self {
        Self {
            max_items,
            is_valid,
            message,
        }
    }
}

impl ValidationRule for EachLine {
    async fn validate(&self, field: &Field<'_>) -> Result<(), RuleError> {
        let Some(text) = field.value.and_then(|value| value.as_str()) else {
            return Ok(());
        };

        let lines = lines(Some(text));

        if lines.len() > self.max_items {
            return Err(field.reject(format!("Ce champ accepte au plus {} lignes.", self.max_items)));
        }

        match lines.iter().find(|line| !(self.is_valid)(&line.to_lowercase())) {
            Some(line) => Err(field.reject(Message::new(self.message).with("line", line))),
            None => Ok(()),
        }
    }
}
