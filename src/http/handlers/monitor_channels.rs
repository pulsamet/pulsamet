use laravel::auth::Authenticated;
use laravel::config::Section;
use laravel::inertia::{self, Page, props};
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::InvalidInput;
use serde_json::{Value, json};

use crate::config::monitoring::Monitoring;
use crate::models::{ChannelSettings, ChannelType, MonitoringPolicy, NotificationChannel, User};
use crate::monitoring::notifications;

pub mod test;

/// Clé de session du secret de signature, affiché une seule fois.
pub const NEW_SECRET: &str = "newSigningSecret";

#[laravel::input]
#[validate(authorize(MonitoringPolicy::manage))]
pub struct ChannelInput {
    #[validate(required, max_length(255))]
    name: String,
    #[serde(rename = "type")]
    kind: ChannelType,
    #[validate(max_length(2000))]
    recipients: Option<String>,
    #[validate(max_length(2048))]
    webhook_url: Option<String>,
    #[validate(max_length(255))]
    bot_token: Option<String>,
    #[validate(max_length(255))]
    chat_id: Option<String>,
    #[serde(default)]
    regenerate_secret: bool,
    #[serde(default)]
    enabled: bool,
    #[serde(default)]
    is_default: bool,
    /// Absent pour les clients de l'API qui ne le connaissent pas : la valeur actuelle est conservée.
    weekly_digest: Option<bool>,
}

pub async fn index(Authenticated(user): Authenticated<User>, request: Request) -> laravel::Result<Page> {
    user.authorize(MonitoringPolicy::manage, ()).await?;

    let channels: Vec<Value> = NotificationChannel::query()
        .order_by(NotificationChannel::name)
        .get()
        .await?
        .iter()
        .map(channel_json)
        .collect();
    let new_secret = request
        .session()
        .ok()
        .and_then(|session| session.get::<String>(NEW_SECRET));

    Ok(inertia::render(
        "Monitoring/Channels",
        props! { channels, newSigningSecret => new_secret },
    ))
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    settings: Section<Monitoring>,
    Valid(input): Valid<ChannelInput>,
) -> laravel::Result<Redirect> {
    user.authorize(MonitoringPolicy::manage, ()).await?;

    let (_, secret) = save(&input, None, &settings).await?;

    Ok(with_secret(
        redirect!(index).with("status", "Le canal a été créé."),
        secret,
    ))
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    channel: NotificationChannel,
    settings: Section<Monitoring>,
    request: Request,
) -> laravel::Result<Redirect> {
    user.authorize(MonitoringPolicy::manage, ()).await?;

    let input: ChannelInput = request.validate().await?;
    let (_, secret) = save(&input, Some(channel), &settings).await?;

    Ok(with_secret(
        Redirect::back().with("status", "Le canal a été mis à jour."),
        secret,
    ))
}

/// Crée ou met à jour un canal ; renvoie le secret de signature s'il vient d'être généré.
pub async fn save(
    input: &ChannelInput,
    channel: Option<NotificationChannel>,
    settings: &Monitoring,
) -> laravel::Result<(NotificationChannel, Option<String>)> {
    let previous = channel
        .as_ref()
        .filter(|channel| channel.kind == input.kind)
        .map(|channel| (*channel.settings).clone())
        .unwrap_or_default();
    let (config, secret) = channel_settings(input, &previous, settings)?;
    let hint = hint(input.kind, &config);
    let weekly_digest = matches!(input.kind, ChannelType::Email | ChannelType::Discord)
        && input
            .weekly_digest
            .or_else(|| channel.as_ref().map(|channel| channel.weekly_digest))
            .unwrap_or(false);

    let channel = match channel {
        Some(mut channel) => {
            update!(channel {
                name: &input.name,
                kind: input.kind,
                hint,
                settings: config,
                enabled: input.enabled,
                is_default: input.is_default,
                weekly_digest,
            })
            .await?;
            channel
        }
        None => {
            create!(NotificationChannel {
                name: &input.name,
                kind: input.kind,
                hint,
                settings: config,
                enabled: input.enabled,
                is_default: input.is_default,
                weekly_digest,
            })
            .await?
        }
    };

    Ok((channel, secret))
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    channel: NotificationChannel,
) -> laravel::Result<Redirect> {
    user.authorize(MonitoringPolicy::manage, ()).await?;

    channel.delete().await?;

    Ok(redirect!(index).with("status", "Le canal a été supprimé."))
}

fn with_secret(redirect: Redirect, secret: Option<String>) -> Redirect {
    match secret {
        Some(secret) => redirect.with(NEW_SECRET, secret),
        None => redirect,
    }
}

/// Les secrets laissés vides sont conservés ; le secret HMAC est généré, jamais saisi.
pub fn channel_settings(
    input: &ChannelInput,
    previous: &ChannelSettings,
    settings: &Monitoring,
) -> laravel::Result<(ChannelSettings, Option<String>)> {
    let mut errors = InvalidInput::new();
    let given = |value: &Option<String>| {
        value
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_owned)
    };
    let mut config = ChannelSettings::default();
    let mut new_secret = None;

    match input.kind {
        ChannelType::Email => {
            let kept = previous.recipients.join(",");
            let recipients: Vec<String> = input
                .recipients
                .as_deref()
                .filter(|value| !value.trim().is_empty())
                .unwrap_or(&kept)
                .split([',', '\n', ';'])
                .map(str::trim)
                .filter(|recipient| !recipient.is_empty())
                .map(str::to_lowercase)
                .collect();
            if recipients.is_empty() || recipients.len() > 20 || !recipients.iter().all(|recipient| is_email(recipient))
            {
                errors.add(
                    "recipients",
                    "Indiquez de 1 à 20 adresses e-mail valides, séparées par des virgules.",
                );
            }
            config.recipients = recipients;
        }
        ChannelType::Discord | ChannelType::Slack => {
            let url = given(&input.webhook_url).or_else(|| previous.webhook_url.clone());
            let allowed = match input.kind {
                ChannelType::Discord => &[
                    "https://discord.com/api/webhooks/",
                    "https://discordapp.com/api/webhooks/",
                ][..],
                _ => &["https://hooks.slack.com/"][..],
            };
            match url {
                Some(url) if allowed.iter().any(|prefix| url.starts_with(prefix)) => config.webhook_url = Some(url),
                _ => {
                    errors.add(
                        "webhook_url",
                        format!("Indiquez une URL de webhook commençant par {}.", allowed[0]),
                    );
                }
            }
        }
        ChannelType::Telegram => {
            config.bot_token = given(&input.bot_token).or_else(|| previous.bot_token.clone());
            config.chat_id = given(&input.chat_id);
            if !config.bot_token.as_deref().is_some_and(is_bot_token) {
                errors.add("bot_token", "Indiquez le jeton du bot, au format 123456:ABC…");
            }
            if !config.chat_id.as_deref().is_some_and(|chat| {
                chat.trim_start_matches('-').chars().all(|c| c.is_ascii_digit()) || chat.starts_with('@')
            }) {
                errors.add(
                    "chat_id",
                    "Indiquez l'identifiant numérique de la conversation ou @canal.",
                );
            }
        }
        ChannelType::Webhook => {
            let url = given(&input.webhook_url).or_else(|| previous.webhook_url.clone());
            match url.as_deref().map(|url| webhook_url_error(url, settings)) {
                Some(None) => config.webhook_url = url,
                Some(Some(message)) => {
                    errors.add("webhook_url", message);
                }
                None => {
                    errors.add("webhook_url", "Indiquez l'URL HTTPS qui recevra les événements.");
                }
            }
            config.signing_secret = match (&previous.signing_secret, input.regenerate_secret) {
                (Some(secret), false) => Some(secret.clone()),
                _ => {
                    let secret = format!("whsec_{}", laravel::str::random(40));
                    new_secret = Some(secret.clone());
                    Some(secret)
                }
            };
        }
        ChannelType::Ntfy | ChannelType::Gotify | ChannelType::Teams => {
            let url = given(&input.webhook_url).or_else(|| previous.webhook_url.clone());
            let (empty, missing_topic) = match input.kind {
                ChannelType::Ntfy => (
                    "Indiquez l'adresse complète du sujet, par exemple https://ntfy.sh/mon-sujet.",
                    true,
                ),
                ChannelType::Gotify => ("Indiquez l'adresse HTTPS du serveur Gotify.", false),
                _ => ("Indiquez l'adresse HTTPS du webhook Teams.", false),
            };
            match url.as_deref() {
                None => {
                    errors.add("webhook_url", empty);
                }
                Some(url) => match webhook_url_error(url, settings) {
                    Some(message) => {
                        errors.add("webhook_url", message);
                    }
                    None if missing_topic && notifications::ntfy_endpoint(url).is_none() => {
                        errors.add("webhook_url", "L'adresse doit se terminer par le nom du sujet.");
                    }
                    None => config.webhook_url = Some(url.to_owned()),
                },
            }
            if matches!(input.kind, ChannelType::Ntfy | ChannelType::Gotify) {
                config.bot_token = given(&input.bot_token).or_else(|| previous.bot_token.clone());
                if input.kind == ChannelType::Gotify && config.bot_token.is_none() {
                    errors.add("bot_token", "Indiquez le jeton de l'application Gotify.");
                }
            }
        }
        ChannelType::Pushover => {
            config.bot_token = given(&input.bot_token).or_else(|| previous.bot_token.clone());
            config.chat_id = given(&input.chat_id).or_else(|| previous.chat_id.clone());
            if config.bot_token.is_none() {
                errors.add("bot_token", "Indiquez le jeton de l'application Pushover.");
            }
            if config.chat_id.is_none() {
                errors.add("chat_id", "Indiquez la clé d'utilisateur ou de groupe Pushover.");
            }
        }
    }

    if errors.is_empty() {
        Ok((config, new_secret))
    } else {
        Err(errors.into())
    }
}

fn webhook_url_error(url: &str, settings: &Monitoring) -> Option<&'static str> {
    let Ok(parsed) = url::Url::parse(url) else {
        return Some("URL invalide.");
    };
    if parsed.scheme() != "https" {
        return Some("Le webhook doit utiliser HTTPS.");
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Some("Ne placez pas d'identifiants dans l'URL.");
    }
    match parsed.host() {
        Some(url::Host::Ipv4(ip)) if !settings.network_policy().permits(ip.into()) => {
            Some("Cette adresse n'est pas publique ; l'administrateur doit l'autoriser explicitement.")
        }
        Some(url::Host::Ipv6(ip)) if !settings.network_policy().permits(ip.into()) => {
            Some("Cette adresse n'est pas publique ; l'administrateur doit l'autoriser explicitement.")
        }
        Some(url::Host::Domain(host)) if host == "localhost" || host.ends_with(".localhost") => {
            Some("Cette adresse n'est pas publique ; l'administrateur doit l'autoriser explicitement.")
        }
        Some(_) => None,
        None => Some("URL invalide."),
    }
}

fn is_email(value: &str) -> bool {
    let Some((local, domain)) = value.split_once('@') else {
        return false;
    };

    !local.is_empty() && domain.contains('.') && !domain.starts_with('.') && !value.contains(char::is_whitespace)
}

fn is_bot_token(value: &str) -> bool {
    value
        .split_once(':')
        .is_some_and(|(id, secret)| !id.is_empty() && id.chars().all(|c| c.is_ascii_digit()) && secret.len() >= 20)
}

/// Repère non secret affiché dans la liste.
pub fn hint(kind: ChannelType, config: &ChannelSettings) -> Option<String> {
    let host = || {
        config
            .webhook_url
            .as_deref()
            .and_then(|url| url::Url::parse(url).ok())
            .and_then(|url| url.host_str().map(str::to_owned))
    };

    match kind {
        ChannelType::Email => Some(
            config
                .recipients
                .iter()
                .map(|recipient| mask_email(recipient))
                .collect::<Vec<_>>()
                .join(", "),
        ),
        ChannelType::Telegram => config
            .chat_id
            .as_deref()
            .map(|chat| format!("conversation …{}", &chat[chat.len().saturating_sub(3)..])),
        ChannelType::Pushover => Some("Pushover".to_owned()),
        _ => host(),
    }
}

fn mask_email(email: &str) -> String {
    match email.split_once('@') {
        Some((local, domain)) => format!("{}…@{domain}", local.chars().next().unwrap_or('?')),
        None => "…".to_owned(),
    }
}

pub fn channel_json(channel: &NotificationChannel) -> Value {
    json!({
        "id": channel.id,
        "name": channel.name,
        "type": channel.kind,
        "typeLabel": channel.kind.label(),
        "hint": channel.hint,
        "enabled": channel.enabled,
        "isDefault": channel.is_default,
        "weeklyDigest": channel.weekly_digest,
        "hasSigningSecret": channel.settings.signing_secret.is_some(),
        "importBatchId": channel.import_batch_id,
        "createdAt": channel.created_at,
    })
}
