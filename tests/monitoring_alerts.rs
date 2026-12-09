mod support;

use app::mail::MonitorAlert;
use app::models::{
    ChannelSettings, ChannelType, JobKind, JobStatus, Monitor, MonitorDomainState, MonitorJob, MonitorSecrets,
    MonitorTlsState, NotificationChannel, OutboxMessage, OutboxStatus,
};
use app::monitoring::{certificates, domains, notifications, scheduler};
use laravel::db::Json;
use laravel::http::client;
use laravel::mail;
use laravel::model::{create, update};
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use pulsamet_monitoring::rdap::{DomainExpiry, RdapError};
use pulsamet_monitoring::{Auth, CheckResult, EXPIRED_CERTIFICATE, ErrorCategory};

const DISCORD_URL: &str = "https://discord.com/api/webhooks/1234/discord-webhook-secret";
const SLACK_URL: &str = "https://hooks.slack.com/services/T000/B000/slack-webhook-secret";
const TELEGRAM_TOKEN: &str = "123456:telegram-bot-secret";

fn at(value: &str) -> Timestamp {
    value.parse().unwrap()
}

fn now() -> Timestamp {
    at("2026-12-08T10:00:00Z")
}

fn days(count: i64) -> i64 {
    count * 86_400
}

async fn monitor() -> laravel::Result<Monitor> {
    Monitor::factory().create().await
}

async fn channel(
    monitor: &Monitor,
    kind: ChannelType,
    settings: ChannelSettings,
) -> laravel::Result<NotificationChannel> {
    let channel = create!(NotificationChannel {
        name: "Canal",
        kind,
        settings: settings,
        enabled: true,
        is_default: false,
        weekly_digest: false,
    })
    .await?;
    monitor.channels().attach(&channel).await?;

    Ok(channel)
}

async fn webhook_channel(monitor: &Monitor) -> laravel::Result<NotificationChannel> {
    let settings = ChannelSettings {
        webhook_url: Some("https://93.184.215.14/hooks/pulsamet".to_owned()),
        signing_secret: Some("whsec_test".to_owned()),
        ..ChannelSettings::default()
    };

    channel(monitor, ChannelType::Webhook, settings).await
}

async fn chat_channels(monitor: &Monitor) -> laravel::Result<()> {
    let discord = ChannelSettings {
        webhook_url: Some(DISCORD_URL.to_owned()),
        ..ChannelSettings::default()
    };
    let slack = ChannelSettings {
        webhook_url: Some(SLACK_URL.to_owned()),
        ..ChannelSettings::default()
    };
    let telegram = ChannelSettings {
        bot_token: Some(TELEGRAM_TOKEN.to_owned()),
        chat_id: Some("-1001".to_owned()),
        ..ChannelSettings::default()
    };
    let email = ChannelSettings {
        recipients: vec!["astreinte@example.test".to_owned()],
        ..ChannelSettings::default()
    };
    channel(monitor, ChannelType::Discord, discord).await?;
    channel(monitor, ChannelType::Slack, slack).await?;
    channel(monitor, ChannelType::Telegram, telegram).await?;
    channel(monitor, ChannelType::Email, email).await?;

    Ok(())
}

async fn outbox(event: &str) -> laravel::Result<Vec<OutboxMessage>> {
    OutboxMessage::query()
        .filter(OutboxMessage::event_type.eq(event))
        .get()
        .await
}

fn settings() -> app::config::monitoring::Monitoring {
    laravel::config()
        .section::<app::config::monitoring::Monitoring>()
        .clone()
}

fn down() -> CheckResult {
    let mut result = CheckResult::failed(ErrorCategory::UnexpectedStatus, "HTTP 503");
    result.status_code = Some(503);
    result
}

async fn play(monitor: &Monitor, results: Vec<CheckResult>) -> laravel::Result<()> {
    let mut at = now();
    for result in results {
        let retry = MonitorJob::query()
            .filter(MonitorJob::monitor_id.eq(monitor.id) & MonitorJob::kind.eq(JobKind::Retry))
            .filter(MonitorJob::status.eq(JobStatus::Pending))
            .first()
            .await?;
        let job = match retry {
            Some(mut retry) => {
                update!(retry {
                    status: JobStatus::Running
                })
                .await?;
                retry
            }
            None => {
                create!(MonitorJob {
                    monitor_id: monitor.id,
                    kind: JobKind::Periodic,
                    scheduled_at: at,
                    config_version: monitor.config_version,
                    attempt: 1,
                    status: JobStatus::Running,
                    in_maintenance: false,
                })
                .await?
            }
        };
        scheduler::finish(job.id, result, at).await?;
        at += 15.seconds();
    }

    Ok(())
}

fn certificate(expires_in_days: i64) -> CheckResult {
    let mut result = CheckResult::up(120);
    result.tls_not_after = Some(now().as_second() + days(expires_in_days));
    result
}

async fn tls_state(monitor: &Monitor) -> laravel::Result<MonitorTlsState> {
    Ok(MonitorTlsState::first_where(MonitorTlsState::monitor_id.eq(monitor.id))
        .await?
        .expect("tls state"))
}

async fn domain_monitor(domain: &str, thresholds: Vec<i64>) -> laravel::Result<Monitor> {
    let mut monitor = monitor().await?;
    update!(monitor {
        registered_domain: Some(domain.to_owned()),
        domain_check_enabled: true,
        domain_thresholds: Json(thresholds),
    })
    .await?;

    Ok(monitor)
}

async fn domain_state(domain: &str) -> laravel::Result<MonitorDomainState> {
    if let Some(state) = MonitorDomainState::first_where(MonitorDomainState::domain.eq(domain)).await? {
        return Ok(state);
    }

    create!(MonitorDomainState {
        domain: domain,
        state: "unknown",
        next_check_at: now(),
        notified_thresholds: Json(Vec::<String>::new()),
    })
    .await
}

fn expiry(expires_in_days: i64) -> Result<DomainExpiry, RdapError> {
    Ok(DomainExpiry {
        expires_at: Some(now().as_second() + days(expires_in_days)),
        source: "https://rdap.example.test/".to_owned(),
    })
}

fn embed(request: &client::Request) -> serde_json::Value {
    let body: serde_json::Value = request.json().unwrap_or_default();

    body["embeds"][0].clone()
}

fn field(embed: &serde_json::Value, name: &str) -> Option<String> {
    embed["fields"].as_array()?.iter().find(|field| field["name"] == name)?["value"]
        .as_str()
        .map(str::to_owned)
}

#[laravel::test]
async fn a_certificate_alert_is_sent_once_per_threshold_until_the_next_one_is_crossed(
    _app: Application,
) -> laravel::Result<()> {
    let monitor = monitor().await?;
    webhook_channel(&monitor).await?;

    for _ in 0..3 {
        certificates::record(&monitor, &certificate(20), now()).await?;
    }

    let alerts = outbox("certificate.expiring").await?;
    assert_eq!(alerts.len(), 1);
    assert_eq!(alerts[0].payload["certificate"]["threshold"], 21);
    assert_eq!(tls_state(&monitor).await?.state, "expiring");

    certificates::record(&monitor, &certificate(20), now() + 360.hours()).await?;

    let alerts = outbox("certificate.expiring").await?;
    assert_eq!(alerts.len(), 2);
    assert!(
        alerts
            .iter()
            .any(|alert| alert.payload["certificate"]["threshold"] == 7)
    );
    assert_eq!(tls_state(&monitor).await?.notified_thresholds.to_vec(), vec![21, 14, 7]);

    Ok(())
}

#[laravel::test]
async fn a_certificate_about_to_be_renewed_automatically_raises_no_alert(_app: Application) -> laravel::Result<()> {
    let monitor = monitor().await?;
    webhook_channel(&monitor).await?;

    certificates::record(&monitor, &certificate(30), now()).await?;

    assert!(outbox("certificate.expiring").await?.is_empty());
    assert_eq!(tls_state(&monitor).await?.state, "valid");

    Ok(())
}

#[laravel::test]
async fn a_renewed_certificate_is_valid_again_and_alerts_restart(_app: Application) -> laravel::Result<()> {
    let monitor = monitor().await?;
    webhook_channel(&monitor).await?;
    certificates::record(&monitor, &certificate(5), now()).await?;
    assert_eq!(outbox("certificate.expiring").await?.len(), 1);

    certificates::record(&monitor, &certificate(90), now() + 24.hours()).await?;

    let state = tls_state(&monitor).await?;
    assert_eq!(state.state, "valid");
    assert!(state.notified_thresholds.is_empty());

    certificates::record(&monitor, &certificate(90), now() + 1920.hours()).await?;
    assert_eq!(outbox("certificate.expiring").await?.len(), 2);

    Ok(())
}

#[laravel::test]
async fn an_expired_certificate_is_flagged_and_a_tls_error_without_certificate_is_invalid(
    _app: Application,
) -> laravel::Result<()> {
    let monitor = monitor().await?;

    certificates::record(&monitor, &certificate(-2), now()).await?;
    assert_eq!(tls_state(&monitor).await?.state, "expired");

    let invalid = CheckResult::failed(ErrorCategory::Tls, "certificat invalide");
    certificates::record(&monitor, &invalid, now() + 1.hours()).await?;

    let state = tls_state(&monitor).await?;
    assert_eq!(state.state, "invalid");
    assert!(state.notified_thresholds.is_empty());

    Ok(())
}

#[laravel::test]
async fn registered_domains_are_resolved_with_compound_suffixes_and_ignore_ip_addresses(
    _app: Application,
) -> laravel::Result<()> {
    let mut monitor = monitor().await?;

    update!(monitor {
        url: Some("https://www.example.co.uk/health".to_owned())
    })
    .await?;
    assert_eq!(
        domains::registered_domain_of(&monitor).as_deref(),
        Some("example.co.uk")
    );

    update!(monitor {
        url: Some("https://93.184.215.14/health".to_owned())
    })
    .await?;
    assert_eq!(domains::registered_domain_of(&monitor), None);

    Ok(())
}

#[laravel::test]
async fn new_domains_are_tracked_once_for_monitors_with_domain_checks(_app: Application) -> laravel::Result<()> {
    domain_monitor("example.org", vec![30]).await?;
    domain_monitor("example.org", vec![7]).await?;

    domains::track_new_domains(now()).await?;
    domains::track_new_domains(now()).await?;

    let tracked = MonitorDomainState::query()
        .filter(MonitorDomainState::domain.eq("example.org"))
        .count()
        .await?;
    assert_eq!(tracked, 1);

    Ok(())
}

#[laravel::test]
async fn a_registry_date_is_stored_with_its_source(_app: Application) -> laravel::Result<()> {
    let state = domain_state("example.org").await?;

    domains::apply(state, expiry(100), now()).await?;

    let state = domain_state("example.org").await?;
    assert_eq!(state.state, "valid");
    assert_eq!(state.expires_at, Some(now() + 2400.hours()));
    assert_eq!(state.source.as_deref(), Some("https://rdap.example.test/"));
    assert_eq!(state.next_check_at, now() + 24.hours());

    Ok(())
}

#[laravel::test]
async fn a_registry_without_a_date_leaves_the_state_unknown_and_keeps_the_last_reliable_value(
    _app: Application,
) -> laravel::Result<()> {
    domains::apply(domain_state("example.org").await?, expiry(100), now()).await?;
    let without_date = Ok(DomainExpiry {
        expires_at: None,
        source: "https://rdap.example.test/".to_owned(),
    });

    domains::apply(domain_state("example.org").await?, without_date, now() + 24.hours()).await?;

    let state = domain_state("example.org").await?;
    assert_eq!(state.state, "unknown");
    assert_eq!(state.expires_at, None);
    assert_eq!(state.last_reliable_expires_at, Some(now() + 2400.hours()));
    assert_eq!(state.last_reliable_at, Some(now()));
    assert!(state.last_error.is_some());

    Ok(())
}

#[laravel::test]
async fn a_rate_limited_registry_is_asked_again_later_without_changing_the_state(
    _app: Application,
) -> laravel::Result<()> {
    domains::apply(domain_state("example.org").await?, expiry(100), now()).await?;
    let limited = Err(RdapError::RateLimited {
        retry_after_seconds: Some(7200),
    });

    domains::apply(domain_state("example.org").await?, limited, now() + 1.hours()).await?;

    let state = domain_state("example.org").await?;
    assert_eq!(state.state, "valid");
    assert_eq!(state.expires_at, Some(now() + 2400.hours()));
    assert_eq!(state.next_check_at, now() + 3.hours());

    Ok(())
}

#[laravel::test]
async fn a_network_failure_makes_the_domain_unknown_and_is_retried_later(_app: Application) -> laravel::Result<()> {
    let failure = Err(RdapError::Network("connexion refusée".to_owned()));

    domains::apply(domain_state("example.org").await?, failure, now()).await?;

    let state = domain_state("example.org").await?;
    assert_eq!(state.state, "unknown");
    assert!(state.last_error.is_some());
    assert_eq!(state.next_check_at, now() + 6.hours());

    Ok(())
}

#[laravel::test]
async fn domain_alerts_are_deduplicated_per_threshold_and_restart_after_a_renewal(
    _app: Application,
) -> laravel::Result<()> {
    let monitor = domain_monitor("example.org", vec![30, 15, 7, 3, 1]).await?;
    webhook_channel(&monitor).await?;

    for _ in 0..2 {
        domains::apply(domain_state("example.org").await?, expiry(20), now()).await?;
    }
    let alerts = outbox("domain.expiring").await?;
    assert_eq!(alerts.len(), 1);
    assert_eq!(alerts[0].payload["domain"]["threshold"], 30);

    domains::apply(domain_state("example.org").await?, expiry(20), now() + 408.hours()).await?;
    let alerts = outbox("domain.expiring").await?;
    assert_eq!(alerts.len(), 2);
    assert!(alerts.iter().any(|alert| alert.payload["domain"]["threshold"] == 3));

    let renewed = expiry(365);
    domains::apply(domain_state("example.org").await?, renewed, now() + 432.hours()).await?;
    let state = domain_state("example.org").await?;
    assert_eq!(state.state, "valid");
    assert!(state.notified_thresholds.is_empty());

    Ok(())
}

#[laravel::test]
async fn each_monitor_of_a_domain_alerts_on_its_own_thresholds(_app: Application) -> laravel::Result<()> {
    let early = domain_monitor("example.org", vec![30]).await?;
    let late = domain_monitor("example.org", vec![5]).await?;
    webhook_channel(&early).await?;
    webhook_channel(&late).await?;

    domains::apply(domain_state("example.org").await?, expiry(20), now()).await?;

    let alerts = outbox("domain.expiring").await?;
    assert_eq!(alerts.len(), 1);
    assert_eq!(alerts[0].payload["monitor"]["id"], early.id.to_string());

    Ok(())
}

#[laravel::test]
async fn the_domain_state_is_independent_from_the_certificate_state(_app: Application) -> laravel::Result<()> {
    let monitor = domain_monitor("example.org", vec![30]).await?;

    certificates::record(&monitor, &certificate(5), now()).await?;
    domains::apply(domain_state("example.org").await?, expiry(300), now()).await?;

    assert_eq!(tls_state(&monitor).await?.state, "expiring");
    assert_eq!(domain_state("example.org").await?.state, "valid");

    Ok(())
}

#[laravel::test]
async fn an_incident_is_delivered_to_every_channel_without_leaking_secrets(_app: Application) -> laravel::Result<()> {
    let http = client::fake();
    let emails = mail::fake();
    let mut monitor = monitor().await?;
    let secrets = MonitorSecrets {
        auth: Auth::Bearer {
            token: "bearer-secret".to_owned(),
        },
        ..MonitorSecrets::default()
    };
    update!(monitor {
        url: Some("https://api.example.test/health?token=url-secret".to_owned()),
        max_retries: 2_i16,
        secrets: Some(secrets),
    })
    .await?;
    chat_channels(&monitor).await?;

    play(&monitor, vec![down(), down(), down()]).await?;
    assert_eq!(notifications::deliver_due(&settings(), 10).await?, 4);

    let expected = [("hooks.slack.com/*", "text"), ("api.telegram.org/*", "text")];
    for (pattern, field) in expected {
        http.assert_sent(|request| {
            let host = pattern.split('/').next().unwrap();
            let body: serde_json::Value = request.json().unwrap_or_default();
            let text = body[field].as_str().unwrap_or_default();
            request.url().contains(host)
                && text.contains("indisponible")
                && text.contains("Le serveur a répondu 503 au lieu de 200-299")
                && text.contains("Panne depuis")
                && text.contains("Tentatives : 3")
                && text.contains("https://api.example.test/health?token=***")
        });
    }
    http.assert_sent(|request| {
        let embed = embed(request);
        request.url() == DISCORD_URL
            && embed["title"]
                .as_str()
                .is_some_and(|title| title.ends_with("est indisponible"))
            && embed["description"] == "Le serveur a répondu 503 au lieu de 200-299."
            && embed["color"] == 0xE5484D
            && field(&embed, "Cible").as_deref() == Some("https://api.example.test/health?token=***")
            && field(&embed, "Tentatives").as_deref() == Some("3")
            && field(&embed, "Code HTTP").as_deref() == Some("503")
            && field(&embed, "Début de la panne").is_some_and(|start| start.starts_with("<t:"))
    });
    http.assert_sent_count(3);
    http.assert_sent(|request| {
        let body = String::from_utf8_lossy(request.body()).into_owned();
        request.url() == format!("https://api.telegram.org/bot{TELEGRAM_TOKEN}/sendMessage") && body.contains("-1001")
    });
    http.assert_sent(|request| request.url() == DISCORD_URL);
    http.assert_sent(|request| request.url() == SLACK_URL);
    http.assert_sent(|request| {
        let body = String::from_utf8_lossy(request.body());
        [
            "bearer-secret",
            "url-secret",
            "discord-webhook-secret",
            "slack-webhook-secret",
        ]
        .iter()
        .all(|secret| !body.contains(secret))
    });

    emails.assert_sent_where::<MonitorAlert>(|sent| {
        let mailable = sent.mailable();
        let content = mailable.lines.join("\n");
        sent.has_to("astreinte@example.test")
            && mailable.title.contains("indisponible")
            && content.contains("Tentatives : 3")
            && content.contains("https://api.example.test/health?token=***")
            && !content.contains("url-secret")
            && !content.contains("bearer-secret")
    });

    for message in outbox("monitor.down").await? {
        assert_eq!(message.status, OutboxStatus::Sent);
    }

    Ok(())
}

#[laravel::test]
async fn a_failure_is_explained_in_plain_language(_app: Application) -> laravel::Result<()> {
    let mut monitor = monitor().await?;
    update!(monitor {
        timeout_ms: 10_000,
        content_match_mode: Some("present".to_owned()),
    })
    .await?;
    let explain = |category: ErrorCategory, code: Option<i32>, detail: Option<&str>| {
        notifications::explain(&monitor, category.as_str(), code, detail)
    };

    assert_eq!(
        explain(ErrorCategory::UnexpectedStatus, Some(502), None),
        "Le serveur a répondu 502 au lieu de 200-299"
    );
    assert_eq!(
        explain(ErrorCategory::Timeout, None, None),
        "Le site n'a pas répondu en 10 secondes"
    );
    assert_eq!(
        explain(ErrorCategory::Tls, None, Some(EXPIRED_CERTIFICATE)),
        "Le certificat de sécurité a expiré"
    );
    assert_eq!(
        explain(ErrorCategory::Tls, None, Some("Certificat invalide ou non approuvé")),
        "Le certificat de sécurité est invalide ou non approuvé"
    );
    assert_eq!(
        explain(ErrorCategory::DnsNxDomain, None, None),
        "Le nom de domaine est introuvable (DNS)"
    );
    assert_eq!(
        explain(ErrorCategory::ConnectionRefused, None, None),
        "La connexion a été refusée"
    );
    assert_eq!(
        explain(ErrorCategory::ContentMismatch, None, None),
        "Le texte attendu est absent de la page"
    );

    Ok(())
}

#[laravel::test]
async fn a_recovery_reports_the_observed_duration_on_every_channel(_app: Application) -> laravel::Result<()> {
    let http = client::fake();
    let emails = mail::fake();
    let mut monitor = monitor().await?;
    update!(monitor { max_retries: 0_i16 }).await?;
    chat_channels(&monitor).await?;

    play(&monitor, vec![down(), CheckResult::up(120)]).await?;
    notifications::deliver_due(&settings(), 10).await?;

    assert_eq!(outbox("monitor.up").await?.len(), 4);
    http.assert_sent(|request| {
        let embed = embed(request);
        embed["title"]
            .as_str()
            .is_some_and(|title| title.ends_with("est rétabli"))
            && field(&embed, "Durée de la panne").as_deref() == Some("15 s")
            && field(&embed, "Temps de réponse").as_deref() == Some("120 ms")
    });
    http.assert_sent(|request| {
        let body: serde_json::Value = request.json().unwrap_or_default();
        body["text"]
            .as_str()
            .is_some_and(|text| text.contains("rétabli") && text.contains("Durée observée : 15 s"))
            && request.url() == SLACK_URL
    });
    emails.assert_sent_where::<MonitorAlert>(|sent| {
        sent.mailable().title.contains("rétabli")
            && sent
                .mailable()
                .lines
                .iter()
                .any(|line| line.contains("Durée observée : 15 s"))
    });

    Ok(())
}

#[laravel::test]
async fn a_provider_error_keeps_a_chat_alert_pending_with_a_backoff(_app: Application) -> laravel::Result<()> {
    let _http = client::fake().with("hooks.slack.com/*", 500);
    let mut monitor = monitor().await?;
    update!(monitor { max_retries: 0_i16 }).await?;
    let slack = ChannelSettings {
        webhook_url: Some(SLACK_URL.to_owned()),
        ..ChannelSettings::default()
    };
    channel(&monitor, ChannelType::Slack, slack).await?;
    play(&monitor, vec![down()]).await?;

    notifications::deliver_due(&settings(), 10).await?;

    let message = &outbox("monitor.down").await?[0];
    assert_eq!(message.status, OutboxStatus::Pending);
    assert_eq!(message.attempts, 1);
    assert_eq!(message.last_error.as_deref(), Some("HTTP 500"));
    assert!(message.next_attempt_at > app::monitoring::now());

    Ok(())
}

#[laravel::test]
async fn expiration_alerts_reach_each_channel_once(_app: Application) -> laravel::Result<()> {
    let http = client::fake();
    let monitor = domain_monitor("example.org", vec![30]).await?;
    chat_channels(&monitor).await?;

    for _ in 0..2 {
        certificates::record(&monitor, &certificate(5), now()).await?;
        domains::apply(domain_state("example.org").await?, expiry(20), now()).await?;
    }

    assert_eq!(outbox("certificate.expiring").await?.len(), 4);
    assert_eq!(outbox("domain.expiring").await?.len(), 4);

    notifications::deliver_due(&settings(), 20).await?;

    http.assert_sent_count(6);
    http.assert_sent(|request| {
        let body: serde_json::Value = request.json().unwrap_or_default();
        body["text"]
            .as_str()
            .is_some_and(|text| text.contains("certificat TLS") && text.contains("Seuil d'alerte : 7 jour(s)"))
            && request.url() == SLACK_URL
    });
    http.assert_sent(|request| {
        embed(request)["title"] == "🟡 Domaine example.org : expire dans 20 jours" && request.url() == DISCORD_URL
    });

    Ok(())
}

#[laravel::test]
async fn an_outage_reaches_a_push_channel_as_urgent_with_a_link(_app: Application) -> laravel::Result<()> {
    let http = client::fake();
    let mut monitor = monitor().await?;
    update!(monitor { max_retries: 0_i16 }).await?;
    let pushover = ChannelSettings {
        bot_token: Some("app-token".to_owned()),
        chat_id: Some("user-key".to_owned()),
        ..ChannelSettings::default()
    };
    channel(&monitor, ChannelType::Pushover, pushover).await?;

    play(&monitor, vec![down()]).await?;
    notifications::deliver_due(&settings(), 10).await?;

    http.assert_sent(|request| {
        let body: serde_json::Value = request.json().unwrap_or_default();
        request.url() == "https://api.pushover.net/1/messages.json"
            && body["priority"] == 1
            && body["url"]
                .as_str()
                .is_some_and(|url| url.ends_with(&format!("/monitors/{}", monitor.id)))
            && body["message"]
                .as_str()
                .is_some_and(|message| message.contains("Tentatives : 1"))
    });

    Ok(())
}
