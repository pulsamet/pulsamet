//! Alertes de monitoring via une outbox durable.
//!
//! Chaque alerte est d'abord écrite dans `monitor_notification_outbox` avec une clé
//! d'idempotence par événement et par canal, puis envoyée en tâche de fond avec un backoff borné.
//! La livraison externe « exactement une fois » ne peut pas être garantie : un envoi réussi dont
//! l'accusé se perd peut être répété, mais jamais une nouvelle alerte pour le même événement.

use hmac::{KeyInit, Mac};
use laravel::db;
use laravel::http::client::{self, PendingRequest};
use laravel::mail;
use laravel::model::update;
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use pulsamet_monitoring::{CheckResult, ErrorCategory};
use serde_json::{Value, json};
use sha2::Sha256;

use crate::cloudflare::incident::spaced;
use crate::config::monitoring::Monitoring;
use crate::mail::MonitorAlert;
use crate::models::{
    ChannelSettings, ChannelType, Monitor, MonitorIncident, MonitorType, NotificationChannel, OutboxMessage,
    OutboxStatus, Site, SiteIntegration,
};
use crate::monitoring::{alert_context, discord, form, scheduler};

pub const PAYLOAD_VERSION: u8 = 1;
/// Détail posé par la sonde HTTP quand le certificat présenté est périmé.
pub use pulsamet_monitoring::EXPIRED_CERTIFICATE;
const MAX_ATTEMPTS: i32 = 6;
const SEND_TIMEOUT_SECONDS: i64 = 10;

pub async fn incident_down(monitor: &Monitor, incident: &MonitorIncident) -> laravel::Result<()> {
    let explanation = explain(
        monitor,
        &incident.error_category,
        incident.status_code,
        incident.detail.as_deref(),
    );
    let title = format!("Pulsamet - {} indisponible : {explanation}", monitor.name);
    let mut lines = vec![
        format!("Panne depuis {}.", clock(incident.first_failure_at)),
        format!("Incident confirmé à {}.", clock(incident.confirmed_at)),
        target_line(monitor),
        format!("Tentatives : {}", incident.attempts),
    ];
    let mut details = json!({
        "incident": incident_json(monitor, incident),
    });
    if let Some(visitors) = alert_context::bounded(alert_context::active_visitors(monitor)).await {
        lines.push(if visitors > 1 {
            format!("{visitors} visiteurs étaient actifs sur le site.")
        } else {
            "1 visiteur était actif sur le site.".to_owned()
        });
        details["visitors"] = json!({ "active": visitors });
    }

    enqueue(
        monitor,
        "monitor.down",
        &incident.id.to_string(),
        Some(incident.id),
        title,
        lines,
        details,
    )
    .await
}

pub async fn incident_up(monitor: &Monitor, incident: &MonitorIncident, result: &CheckResult) -> laravel::Result<()> {
    let ended_at = incident.ended_at.unwrap_or_else(crate::monitoring::now);
    let duration = observed_duration(incident.first_failure_at, ended_at);
    let title = format!("Pulsamet - {} rétabli", monitor.name);
    let mut lines = vec![
        format!("Rétabli à {}.", clock(ended_at)),
        format!("Durée observée : {duration}."),
    ];
    if let Some(latency) = result.latency_ms {
        lines.push(format!("Dernier contrôle réussi en {latency} ms."));
    }
    let mut details = json!({
        "incident": incident_json(monitor, incident),
        "check": { "latency_ms": result.latency_ms, "status_code": result.status_code },
    });
    if let Some(lost) = alert_context::bounded(alert_context::lost_visits(monitor, incident)).await {
        lines.push(format!("Environ {} visites perdues (estimation).", spaced(lost)));
        details["impact"] = json!({ "lost_visits": lost });
    }
    if let Some(errors) = alert_context::bounded(alert_context::cloudflare_errors(monitor, incident)).await {
        lines.push(errors.line());
        details["cloudflare"] = errors.json();
    }

    enqueue(
        monitor,
        "monitor.up",
        &incident.id.to_string(),
        Some(incident.id),
        title,
        lines,
        details,
    )
    .await
}

/// Alerte de lenteur : le moniteur reste opérationnel, il n'y a ni incident ni impact sur la disponibilité.
pub async fn response_slow(
    monitor: &Monitor,
    latency_ms: u32,
    threshold_ms: i32,
    at: Timestamp,
) -> laravel::Result<()> {
    let title = format!("Pulsamet - {} répond lentement", monitor.name);
    let lines = vec![
        format!(
            "Le temps de réponse est de {latency_ms} ms, au-dessus du seuil de {threshold_ms} ms depuis {} vérifications de suite.",
            scheduler::SLOW_CHECKS_TO_CHANGE
        ),
        "Le service reste disponible.".to_owned(),
        target_line(monitor),
    ];
    let details = json!({ "response_time": { "latency_ms": latency_ms, "threshold_ms": threshold_ms } });
    let subject = format!("{}:{}", monitor.id, at.as_second());

    enqueue(monitor, "monitor.slow", &subject, None, title, lines, details).await
}

pub async fn response_normal(
    monitor: &Monitor,
    latency_ms: u32,
    threshold_ms: i32,
    at: Timestamp,
) -> laravel::Result<()> {
    let title = format!("Pulsamet - {} : temps de réponse revenu à la normale", monitor.name);
    let lines = vec![
        format!(
            "Le temps de réponse est de {latency_ms} ms, sous le seuil de {threshold_ms} ms depuis {} vérifications de suite.",
            scheduler::SLOW_CHECKS_TO_CHANGE
        ),
        target_line(monitor),
    ];
    let details = json!({ "response_time": { "latency_ms": latency_ms, "threshold_ms": threshold_ms } });
    let subject = format!("{}:{}", monitor.id, at.as_second());

    enqueue(monitor, "monitor.slow_recovered", &subject, None, title, lines, details).await
}

pub async fn certificate_expiring(
    monitor: &Monitor,
    expires_at: Timestamp,
    days: i64,
    threshold: i64,
) -> laravel::Result<()> {
    let title = format!(
        "Pulsamet - certificat TLS de {} : expiration dans {days} jour(s)",
        monitor.name
    );
    let lines = vec![
        format!("Cible : {}", monitor.display_target()),
        format!("Expiration : {}", clock(expires_at)),
        format!("Seuil d'alerte : {threshold} jour(s)."),
    ];
    let details = json!({
        "certificate": { "expires_at": expires_at.to_string(), "days_left": days, "threshold": threshold },
    });
    let subject = format!("{}:{}:{threshold}", monitor.id, expires_at.as_second());

    enqueue(monitor, "certificate.expiring", &subject, None, title, lines, details).await
}

pub async fn domain_expiring(
    monitor: &Monitor,
    domain: &str,
    expires_at: Timestamp,
    days: i64,
    threshold: i64,
) -> laravel::Result<()> {
    let state = if days < 0 { "expiré" } else { "expiration proche" };
    let title = format!("Pulsamet - domaine {domain} : {state}");
    let lines = vec![
        format!("Expiration annoncée par le registre : {}", clock(expires_at)),
        format!("Jours restants : {days}."),
        format!("Seuil d'alerte : {threshold} jour(s)."),
    ];
    let details = json!({
        "domain": { "name": domain, "expires_at": expires_at.to_string(), "days_left": days, "threshold": threshold },
    });
    let subject = format!("{domain}:{}:{threshold}", expires_at.as_second());

    enqueue(monitor, "domain.expiring", &subject, None, title, lines, details).await
}

async fn enqueue(
    monitor: &Monitor,
    event_type: &str,
    subject: &str,
    incident_id: Option<Uuid>,
    title: String,
    lines: Vec<String>,
    details: Value,
) -> laravel::Result<()> {
    let channels: Vec<NotificationChannel> = monitor
        .channels()
        .query()
        .filter(NotificationChannel::enabled.eq(true))
        .get()
        .await?;

    let mut subject_json = json!({
        "monitor": {
            "id": monitor.id,
            "name": monitor.name,
            "type": monitor.kind.as_str(),
            "target": monitor.display_target(),
        },
    });
    merge(&mut subject_json, details);

    let alert = Alert {
        event_type,
        subject,
        monitor_id: Some(monitor.id),
        incident_id,
        title,
        lines,
        url: dashboard_url(monitor),
        details: subject_json,
    };

    enqueue_to(channels, alert).await
}

/// Alerte d'un site connecté à Cloudflare : le token ne fonctionne plus. Elle part une fois par
/// passage à « à reconnecter », vers l'union des canaux actifs des moniteurs du site.
pub async fn integration_disconnected(site: &Site, integration: &SiteIntegration) -> laravel::Result<()> {
    let zone = &integration.config.zone_name;
    let alert = Alert {
        event_type: "integration.disconnected",
        subject: &format!("{}:{}:{}", site.id, integration.id, integration.generation),
        monitor_id: None,
        incident_id: None,
        title: format!("Pulsamet - connexion Cloudflare à refaire : {}", site.name),
        lines: vec![
            format!(
                "Cloudflare refuse le token du site {} (révoqué, expiré ou sans permission).",
                site.name
            ),
            "La synchronisation est arrêtée : remplacez le token dans les paramètres du site.".to_owned(),
            format!("Zone : {zone}"),
        ],
        url: format!("{}/sites/{}/edit", app_url(), site.id),
        details: json!({ "site": { "id": site.id, "name": site.name, "domain": site.domain } }),
    };

    enqueue_to(site_channels(site).await?, alert).await
}

/// Alerte croisée d'un site (suivi cassé, erreurs vues par les visiteurs) et sa résolution.
/// `subject` identifie l'alerte : ouverture et résolution ne partent qu'une fois par canal.
pub async fn site_alert(
    site: &Site,
    event_type: &str,
    subject: &str,
    title: String,
    lines: Vec<String>,
    details: Value,
) -> laravel::Result<()> {
    let mut site_details = json!({ "site": { "id": site.id, "name": site.name, "domain": site.domain } });
    merge(&mut site_details, details);
    let alert = Alert {
        event_type,
        subject,
        monitor_id: None,
        incident_id: None,
        title,
        lines,
        url: format!("{}/sites/{}/cloudflare", app_url(), site.id),
        details: site_details,
    };

    enqueue_to(site_channels(site).await?, alert).await
}

/// Union des canaux actifs des moniteurs du site.
async fn site_channels(site: &Site) -> laravel::Result<Vec<NotificationChannel>> {
    let mut channels: Vec<NotificationChannel> = Vec::new();
    for monitor in Monitor::query().filter(Monitor::site_id.eq(site.id)).get().await? {
        let enabled = monitor
            .channels()
            .query()
            .filter(NotificationChannel::enabled.eq(true))
            .get()
            .await?;
        for channel in enabled {
            if !channels.iter().any(|known| known.id == channel.id) {
                channels.push(channel);
            }
        }
    }

    Ok(channels)
}

struct Alert<'a> {
    event_type: &'a str,
    subject: &'a str,
    monitor_id: Option<Uuid>,
    incident_id: Option<Uuid>,
    title: String,
    lines: Vec<String>,
    url: String,
    /// Objet JSON fusionné dans la charge utile : le moniteur ou le site concerné, et les détails de l'événement.
    details: Value,
}

fn merge(target: &mut Value, extra: Value) {
    if let (Value::Object(target), Value::Object(extra)) = (target, extra) {
        target.extend(extra);
    }
}

async fn enqueue_to(channels: Vec<NotificationChannel>, alert: Alert<'_>) -> laravel::Result<()> {
    if channels.is_empty() {
        return Ok(());
    }

    let Alert {
        event_type,
        subject,
        monitor_id,
        incident_id,
        title,
        lines,
        url,
        details,
    } = alert;
    let event_id = laravel::str::uuid();
    let now = crate::monitoring::now();
    let mut payload = json!({
        "version": PAYLOAD_VERSION,
        "event": event_type,
        "event_id": event_id,
        "occurred_at": now.to_string(),
        "title": title,
        "lines": lines,
        "url": url,
    });
    merge(&mut payload, details);

    for channel in channels {
        let key = format!("{event_type}:{subject}:{}", channel.id);
        let channel_id = channel.id;
        db::query!(
            "INSERT INTO monitor_notification_outbox
                (event_id, idempotency_key, monitor_id, incident_id, channel_id, event_type, payload, status, attempts, next_attempt_at, created_at, updated_at)
            VALUES ({event_id}, {key}, {monitor_id}, {incident_id}, {channel_id}, {event_type}, {payload}, 'pending', 0, {now}, {now}, {now})
            ON CONFLICT (idempotency_key) DO NOTHING"
        )
        .insert()
        .await?;
    }

    Ok(())
}

/// Envoie les alertes dues et renvoie le nombre de messages traités.
pub async fn deliver_due(settings: &Monitoring, limit: i64) -> laravel::Result<usize> {
    let now = crate::monitoring::now();
    let lease = now + 2.minutes();
    let ids: Vec<i64> = db::query!(
        "UPDATE monitor_notification_outbox SET next_attempt_at = {lease}, updated_at = {now}
        WHERE id IN (
            SELECT id FROM monitor_notification_outbox
            WHERE status = 'pending' AND next_attempt_at <= {now}
            ORDER BY next_attempt_at
            LIMIT {limit}
            FOR UPDATE SKIP LOCKED
        )
        RETURNING id"
    )
    .update_returning_all_as()
    .await?;

    let messages = OutboxMessage::query()
        .filter(OutboxMessage::id.is_in(ids))
        .get()
        .await?;
    let count = messages.len();
    for message in messages {
        deliver(message, settings).await?;
    }

    Ok(count)
}

async fn deliver(mut message: OutboxMessage, settings: &Monitoring) -> laravel::Result<()> {
    let Some(channel) = NotificationChannel::find(message.channel_id).await? else {
        return Ok(());
    };

    let outcome = if channel.enabled {
        send(&channel, &message.payload, settings).await
    } else {
        Err("Canal désactivé".to_owned())
    };
    let attempts = message.attempts + 1;
    let now = crate::monitoring::now();

    match outcome {
        Ok(()) => {
            update!(message {
                status: OutboxStatus::Sent,
                attempts,
                sent_at: Some(now),
                last_error: None::<String>,
            })
            .await?
        }
        Err(error) => {
            let exhausted = attempts >= MAX_ATTEMPTS || !channel.enabled;
            tracing::warn!(channel = channel.id, attempts, error = %error, "monitoring notification failed");
            update!(message {
                status: if exhausted {
                    OutboxStatus::Failed
                } else {
                    OutboxStatus::Pending
                },
                attempts,
                next_attempt_at: now + backoff(attempts),
                last_error: Some(error),
            })
            .await?
        }
    };

    Ok(())
}

/// 30 s, 1 min, 2 min… plafonné à une heure.
fn backoff(attempts: i32) -> laravel::time::Span {
    let seconds = 30_i64.saturating_mul(1_i64 << (attempts - 1).clamp(0, 10)).min(3600);

    seconds.seconds()
}

/// Envoie un message de test, sans passer par l'outbox.
pub async fn test(channel: &NotificationChannel, settings: &Monitoring) -> Result<(), String> {
    let payload = json!({
        "version": PAYLOAD_VERSION,
        "event": "channel.test",
        "event_id": laravel::str::uuid(),
        "occurred_at": crate::monitoring::now().to_string(),
        "title": format!("Pulsamet - test du canal « {} »", channel.name),
        "lines": ["Ce message confirme que le canal reçoit les alertes de monitoring."],
        "url": Value::Null,
    });

    send(channel, &payload, settings).await
}

async fn send(channel: &NotificationChannel, payload: &Value, settings: &Monitoring) -> Result<(), String> {
    let config: &ChannelSettings = &channel.settings;
    let text = plain_text(payload);

    match channel.kind {
        ChannelType::Email => send_email(config, payload).await,
        ChannelType::Discord => send_discord(config, discord::alert(payload)).await,
        ChannelType::Slack => {
            post(required(&config.webhook_url)?, None, |request| {
                request.json(json!({ "text": text }))
            })
            .await
        }
        ChannelType::Telegram => {
            let url = format!(
                "https://api.telegram.org/bot{}/sendMessage",
                required(&config.bot_token)?
            );
            let chat_id = required(&config.chat_id)?.to_owned();
            post(&url, None, |request| {
                request.json(
                    json!({ "chat_id": chat_id, "text": truncate(&text, 4000), "disable_web_page_preview": true }),
                )
            })
            .await
        }
        ChannelType::Ntfy => {
            let (server, topic) = ntfy_endpoint(required(&config.webhook_url)?).ok_or("Canal incomplet")?;
            let event = payload["event"].as_str().unwrap_or_default();
            let mut body = json!({
                "topic": topic,
                "title": payload["title"],
                "message": message(payload),
                "priority": if event == "monitor.down" { 4 } else { 3 },
                "tags": [match event {
                    "monitor.down" => "rotating_light",
                    "monitor.up" | "site.tracking_restored" | "site.errors_resolved" => "white_check_mark",
                    _ => "warning",
                }],
            });
            if let Some(url) = payload["url"].as_str() {
                body["click"] = json!(url);
            }
            let token = config.bot_token.as_deref().filter(|token| !token.is_empty());
            post(&server, Some(settings), |request| {
                let request = request.json(body);
                match token {
                    Some(token) => request.header("Authorization", format!("Bearer {token}")),
                    None => request,
                }
            })
            .await
        }
        ChannelType::Gotify => {
            let url = format!("{}/message", required(&config.webhook_url)?.trim_end_matches('/'));
            let token = required(&config.bot_token)?;
            let mut body = json!({
                "title": payload["title"],
                "message": message(payload),
                "priority": if payload["event"] == "monitor.down" { 8 } else { 5 },
            });
            if let Some(link) = payload["url"].as_str() {
                body["extras"] = json!({ "client::notification": { "click": { "url": link } } });
            }
            post(&url, Some(settings), |request| {
                request.header("X-Gotify-Key", token).json(body)
            })
            .await
        }
        ChannelType::Teams => {
            let mut blocks = vec![json!({
                "type": "TextBlock",
                "text": payload["title"].as_str().unwrap_or("Pulsamet"),
                "weight": "Bolder",
                "wrap": true,
            })];
            blocks.extend(
                lines(payload)
                    .into_iter()
                    .map(|line| json!({ "type": "TextBlock", "text": line, "wrap": true })),
            );
            let mut card = json!({
                "$schema": "http://adaptivecards.io/schemas/adaptive-card.json",
                "type": "AdaptiveCard",
                "version": "1.4",
                "body": blocks,
            });
            if let Some(url) = payload["url"].as_str() {
                card["actions"] = json!([{ "type": "Action.OpenUrl", "title": "Ouvrir dans Pulsamet", "url": url }]);
            }
            let body = json!({
                "type": "message",
                "attachments": [{ "contentType": "application/vnd.microsoft.card.adaptive", "content": card }],
            });
            post(required(&config.webhook_url)?, Some(settings), |request| {
                request.json(body)
            })
            .await
        }
        ChannelType::Pushover => {
            let mut body = json!({
                "token": required(&config.bot_token)?,
                "user": required(&config.chat_id)?,
                "title": payload["title"],
                "message": truncate(&message(payload), 1024),
                "priority": if payload["event"] == "monitor.down" { 1 } else { 0 },
            });
            if let Some(url) = payload["url"].as_str() {
                body["url"] = json!(url);
                body["url_title"] = json!("Ouvrir dans Pulsamet");
            }
            post("https://api.pushover.net/1/messages.json", None, |request| {
                request.json(body)
            })
            .await
        }
        ChannelType::Webhook => {
            let body = serde_json::to_vec(payload).map_err(|_| "Charge utile invalide".to_owned())?;
            let timestamp = crate::monitoring::now().as_second().to_string();
            let signature = sign(required(&config.signing_secret)?, &timestamp, &body);
            let event = payload["event"].as_str().unwrap_or_default().to_owned();
            let event_id = payload["event_id"].as_str().unwrap_or_default().to_owned();
            post(required(&config.webhook_url)?, Some(settings), |request| {
                request
                    .header("X-Pulsamet-Event", &event)
                    .header("X-Pulsamet-Event-Id", &event_id)
                    .header("X-Pulsamet-Timestamp", &timestamp)
                    .header("X-Pulsamet-Signature", format!("v1={signature}"))
                    .body(body, "application/json")
            })
            .await
        }
    }
}

pub async fn send_discord(config: &ChannelSettings, body: Value) -> Result<(), String> {
    post(required(&config.webhook_url)?, None, |request| request.json(body)).await
}

/// Signature HMAC-SHA256 de `"{timestamp}.{corps}"`, en hexadécimal.
pub fn sign(secret: &str, timestamp: &str, body: &[u8]) -> String {
    let Ok(mut mac) = hmac::Hmac::<Sha256>::new_from_slice(secret.as_bytes()) else {
        return String::new();
    };
    mac.update(timestamp.as_bytes());
    mac.update(b".");
    mac.update(body);

    hex::encode(mac.finalize().into_bytes())
}

async fn send_email(config: &ChannelSettings, payload: &Value) -> Result<(), String> {
    let alert = || MonitorAlert {
        title: payload["title"].as_str().unwrap_or("Pulsamet").to_owned(),
        lines: lines(payload),
        url: payload["url"].as_str().map(str::to_owned),
    };

    for recipient in &config.recipients {
        mail::to(recipient.as_str())
            .send(alert())
            .await
            .map_err(|_| "Envoi de l'e-mail impossible".to_owned())?;
    }

    Ok(())
}

/// POST vers un webhook, sans proxy ni redirection. Les hôtes de Discord, Slack et Telegram sont
/// imposés à la saisie ; un webhook générique (`policy`) est validé contre la politique réseau
/// puis épinglé, pour qu'une URL de webhook ne serve pas à joindre un réseau interne.
async fn post(
    url: &str,
    policy: Option<&Monitoring>,
    build: impl FnOnce(PendingRequest) -> PendingRequest,
) -> Result<(), String> {
    let parsed = url::Url::parse(url).map_err(|_| "URL de destination invalide".to_owned())?;
    if parsed.scheme() != "https" {
        return Err("Seules les destinations HTTPS sont permises".to_owned());
    }
    let host = parsed.host_str().ok_or("URL de destination invalide")?.to_owned();
    let pinned = match policy {
        Some(settings) => Some(
            settings
                .network_policy()
                .resolve(
                    &host,
                    parsed.port_or_known_default().unwrap_or(443),
                    std::time::Duration::from_secs(5),
                )
                .await
                .map_err(|_| "Destination interdite ou introuvable".to_owned())?,
        ),
        None => None,
    };

    let request = client::post(url)
        .timeout(SEND_TIMEOUT_SECONDS.seconds())
        .configure_transport(move |transport| {
            let transport = transport.redirect(client::reqwest::redirect::Policy::none()).no_proxy();
            match &pinned {
                Some(addresses) => transport.resolve_to_addrs(&host, addresses),
                None => transport,
            }
        });

    match build(request).send().await {
        Ok(response) if response.successful() => Ok(()),
        Ok(response) => Err(format!("HTTP {}", response.status().as_u16())),
        Err(error) if error.is_timeout() => Err("Délai dépassé".to_owned()),
        Err(_) => Err("Connexion impossible".to_owned()),
    }
}

fn required(value: &Option<String>) -> Result<&str, String> {
    value
        .as_deref()
        .filter(|value| !value.is_empty())
        .ok_or_else(|| "Canal incomplet".to_owned())
}

fn lines(payload: &Value) -> Vec<String> {
    payload["lines"]
        .as_array()
        .map(|lines| lines.iter().filter_map(Value::as_str).map(str::to_owned).collect())
        .unwrap_or_default()
}

fn message(payload: &Value) -> String {
    lines(payload).join("\n")
}

/// Racine du serveur ntfy et nom du sujet, tirés de l'adresse complète du sujet.
pub fn ntfy_endpoint(url: &str) -> Option<(String, String)> {
    let mut parsed = url::Url::parse(url).ok()?;
    let mut segments = parsed.path_segments()?.map(str::to_owned).collect::<Vec<_>>();
    while segments.last().is_some_and(String::is_empty) {
        segments.pop();
    }
    let topic = segments.pop().filter(|topic| !topic.is_empty())?;
    parsed.set_path(&format!("/{}", segments.join("/")));
    parsed.set_query(None);
    parsed.set_fragment(None);

    Some((parsed.to_string(), topic))
}

fn plain_text(payload: &Value) -> String {
    let mut text = payload["title"].as_str().unwrap_or("Pulsamet").to_owned();
    for line in lines(payload) {
        text.push('\n');
        text.push_str(&line);
    }
    if let Some(url) = payload["url"].as_str() {
        text.push('\n');
        text.push_str(url);
    }

    text
}

fn truncate(text: &str, max_chars: usize) -> String {
    text.chars().take(max_chars).collect()
}

fn incident_json(monitor: &Monitor, incident: &MonitorIncident) -> Value {
    json!({
        "id": incident.id,
        "first_failure_at": incident.first_failure_at.to_string(),
        "confirmed_at": incident.confirmed_at.to_string(),
        "ended_at": incident.ended_at.map(|at| at.to_string()),
        "duration_seconds": incident.ended_at.map(|ended| (ended.as_second() - incident.first_failure_at.as_second()).max(0)),
        "error_category": incident.error_category,
        "error_label": category(&incident.error_category).map(ErrorCategory::label),
        "explanation": explain(monitor, &incident.error_category, incident.status_code, incident.detail.as_deref()),
        "status_code": incident.status_code,
        "attempts": incident.attempts,
    })
}

/// Cause de la panne en une phrase pour un non-technicien, sans point final, identique sur tous les canaux.
/// Elle n'utilise que ce que la sonde a réellement observé : code HTTP, délai configuré, mode de contrôle du contenu.
pub fn explain(monitor: &Monitor, error_category: &str, status_code: Option<i32>, detail: Option<&str>) -> String {
    let Some(error) = category(error_category) else {
        return "Cause inconnue".to_owned();
    };
    let timeout = timeout_label(monitor.timeout_ms);

    match error {
        ErrorCategory::UnexpectedStatus => {
            let expected = monitor
                .http
                .as_ref()
                .map(|http| form::format_status_ranges(&http.expected_status))
                .filter(|ranges| !ranges.is_empty());
            match (status_code, expected) {
                (Some(code), Some(expected)) => format!("Le serveur a répondu {code} au lieu de {expected}"),
                (Some(code), None) => format!("Le serveur a répondu {code}, un code inattendu"),
                _ => "Le serveur a répondu avec un code inattendu".to_owned(),
            }
        }
        ErrorCategory::Timeout => match monitor.kind {
            MonitorType::Http => format!("Le site n'a pas répondu en {timeout}"),
            MonitorType::Icmp => format!("Le serveur n'a pas répondu au ping en {timeout}"),
            MonitorType::Dns => format!("Le serveur DNS n'a pas répondu en {timeout}"),
            MonitorType::Tcp => format!("Le serveur n'a pas répondu en {timeout}"),
            MonitorType::Heartbeat => format!("La tâche n'a pas répondu en {timeout}"),
        },
        ErrorCategory::Tls if detail == Some(EXPIRED_CERTIFICATE) => "Le certificat de sécurité a expiré".to_owned(),
        ErrorCategory::Tls => "Le certificat de sécurité est invalide ou non approuvé".to_owned(),
        ErrorCategory::Dns => "Le nom de domaine n'a pas pu être résolu (DNS)".to_owned(),
        ErrorCategory::DnsNxDomain => "Le nom de domaine est introuvable (DNS)".to_owned(),
        ErrorCategory::DnsServFail => "Le serveur DNS n'a pas pu répondre correctement (SERVFAIL)".to_owned(),
        ErrorCategory::DnsMismatch => "La réponse DNS ne correspond pas à ce qui est attendu".to_owned(),
        ErrorCategory::ConnectionRefused => "La connexion a été refusée".to_owned(),
        ErrorCategory::Connection => "Impossible de se connecter au serveur".to_owned(),
        ErrorCategory::ContentMismatch if monitor.content_match_mode.as_deref() == Some("absent") => {
            "Un texte interdit est présent dans la page".to_owned()
        }
        ErrorCategory::ContentMismatch => "Le texte attendu est absent de la page".to_owned(),
        ErrorCategory::ContentUndetermined => "Le contenu de la page n'a pas pu être vérifié".to_owned(),
        ErrorCategory::AssertionFailed => "Une vérification de la réponse JSON a échoué".to_owned(),
        ErrorCategory::AssertionUndetermined => "La réponse JSON n'a pas pu être vérifiée".to_owned(),
        ErrorCategory::IcmpUnreachable => "Le serveur est injoignable (ping)".to_owned(),
        ErrorCategory::ForbiddenRedirect => "Le site redirige vers une adresse non autorisée".to_owned(),
        ErrorCategory::ForbiddenTarget => "L'adresse surveillée n'est pas autorisée".to_owned(),
        ErrorCategory::ProbeUnavailable => "Pulsamet n'a pas pu lancer cette vérification sur son serveur".to_owned(),
        ErrorCategory::HeartbeatMissed => match detail {
            Some(elapsed) => format!("La tâche n'a pas donné signe de vie depuis {elapsed}"),
            None => "La tâche ne s'est jamais signalée".to_owned(),
        },
        ErrorCategory::Internal => "Une erreur interne de Pulsamet a empêché la vérification".to_owned(),
    }
}

fn timeout_label(timeout_ms: i32) -> String {
    match timeout_ms {
        1000 => "1 seconde".to_owned(),
        ms if ms % 1000 == 0 => format!("{} secondes", ms / 1000),
        ms => format!("{ms} ms"),
    }
}

pub fn category(value: &str) -> Option<ErrorCategory> {
    ErrorCategory::parse(value)
}

fn target_line(monitor: &Monitor) -> String {
    match monitor.kind {
        MonitorType::Heartbeat => "Type : tâche planifiée".to_owned(),
        _ => format!("Cible : {} ({})", monitor.display_target(), protocol(monitor)),
    }
}

fn protocol(monitor: &Monitor) -> &'static str {
    match monitor.kind {
        crate::models::MonitorType::Http if monitor.is_https() => "HTTPS",
        crate::models::MonitorType::Http => "HTTP",
        crate::models::MonitorType::Icmp => "ICMP",
        crate::models::MonitorType::Tcp => "TCP",
        crate::models::MonitorType::Dns => "DNS",
        crate::models::MonitorType::Heartbeat => "",
    }
}

pub fn clock(at: Timestamp) -> String {
    at.strftime("%Y-%m-%d %H:%M UTC").to_string()
}

/// Durée lisible, ex. « 1 h 05 min » ou « 42 s ».
pub fn observed_duration(from: Timestamp, to: Timestamp) -> String {
    let seconds = (to.as_second() - from.as_second()).max(0);
    let (hours, minutes) = (seconds / 3600, (seconds % 3600) / 60);

    match (hours, minutes) {
        (0, 0) => format!("{seconds} s"),
        (0, _) => format!("{minutes} min"),
        _ => format!("{hours} h {minutes:02} min"),
    }
}

fn dashboard_url(monitor: &Monitor) -> String {
    format!("{}/monitors/{}", app_url(), monitor.id)
}

fn app_url() -> String {
    laravel::config().app.url.trim_end_matches('/').to_owned()
}
