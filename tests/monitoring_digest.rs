mod support;

use app::mail::MonitoringDigest;
use app::models::{ChannelSettings, ChannelType, Monitor, MonitorIncident, NotificationChannel, Site};
use app::monitoring::digest;
use laravel::http::client;
use laravel::mail;
use laravel::model::{create, update};
use laravel::testing::prelude::*;
use laravel::time::{Timestamp, ToSpan};
use pulsamet_analytics::{EventRow, insert_events};
use pulsamet_cloudflare::{MetricRow, insert_metrics};
use support::TestClickhouse;
use time::OffsetDateTime;

const DISCORD_URL: &str = "https://discord.com/api/webhooks/1234/discord-webhook-secret";
const NOW: &str = "2026-12-10T12:00:00Z";

fn at(value: &str) -> Timestamp {
    value.parse().unwrap()
}

async fn channel(kind: ChannelType, weekly_digest: bool, recipient: &str) -> laravel::Result<NotificationChannel> {
    create!(NotificationChannel {
        name: "Canal",
        kind,
        settings: (ChannelSettings {
            recipients: vec![recipient.to_owned()],
            ..ChannelSettings::default()
        }),
        enabled: true,
        is_default: false,
        weekly_digest,
    })
    .await
}

async fn monitor(name: &str, channel: &NotificationChannel) -> laravel::Result<Monitor> {
    let mut monitor = Monitor::factory().create().await?;
    update!(monitor { name: name }).await?;
    monitor.channels().attach(channel).await?;

    Ok(monitor)
}

async fn site_monitor(name: &str, channel: &NotificationChannel) -> laravel::Result<(Site, Monitor)> {
    let mut site = Site::factory().create().await?;
    update!(site { name: name }).await?;
    let mut monitor = monitor(name, channel).await?;
    update!(monitor { site_id: Some(site.id) }).await?;

    Ok((site, monitor))
}

async fn visit(clickhouse: &TestClickhouse, site: &Site, visitor: u64, path: &str, when: &str, referrer: &str) {
    let when = OffsetDateTime::from_unix_timestamp_nanos(at(when).as_nanosecond()).unwrap();
    let row = EventRow {
        site_id: site.id.cast_unsigned(),
        event_id: laravel::str::uuid(),
        visit_id: laravel::str::uuid(),
        visitor_key: visitor,
        occurred_at: when,
        received_at: when,
        kind: "pageview".to_owned(),
        name: "pageview".to_owned(),
        hostname: site.domain.clone(),
        path: path.to_owned(),
        referrer_domain: referrer.to_owned(),
        utm_source: String::new(),
        utm_medium: String::new(),
        utm_campaign: String::new(),
        utm_term: String::new(),
        utm_content: String::new(),
        device: "desktop".to_owned(),
        browser: "Firefox".to_owned(),
        browser_version: "121".to_owned(),
        os: "Linux".to_owned(),
        country: "FR".to_owned(),
        language: "fr".to_owned(),
        props: Vec::new(),
        from_server: false,
    };
    insert_events(clickhouse.service.client(), &[row]).await.unwrap();
}

fn metric(metric: &'static str, dimension: &str, value: u64) -> MetricRow {
    MetricRow {
        bucket: at("2026-12-08T10:00:00Z").as_second(),
        dataset: if metric == "action" { "security" } else { "http" },
        metric,
        dimension: dimension.to_owned(),
        value,
        estimated: false,
    }
}

#[laravel::test]
async fn the_report_goes_only_to_subscribed_email_channels(app: Application) -> laravel::Result<()> {
    let clickhouse = TestClickhouse::start(&app).await;
    let emails = mail::fake();
    let team = channel(ChannelType::Email, true, "equipe@example.test").await?;
    let other = channel(ChannelType::Email, false, "autre@example.test").await?;
    let slack = channel(ChannelType::Slack, true, "slack@example.test").await?;
    let monitor = monitor("Site vitrine", &team).await?;
    monitor.channels().attach(&other).await?;
    monitor.channels().attach(&slack).await?;
    let started = laravel::now().timestamp() - 48.hours();
    create!(MonitorIncident {
        monitor_id: monitor.id,
        first_failure_at: started,
        confirmed_at: started,
        ended_at: Some(started + 14.minutes()),
        end_reason: Some("recovered"),
        error_category: "unexpected_status",
        attempts: 3,
        down_notified: true,
        imported: false,
    })
    .await?;

    digest::send(&clickhouse.service).await?;

    emails.assert_sent_times::<MonitoringDigest>(1);
    emails.assert_sent_where::<MonitoringDigest>(|sent| {
        let mailable = sent.mailable();
        sent.has_to("equipe@example.test")
            && mailable.title.starts_with("Pulsamet - Rapport hebdomadaire du ")
            && mailable.headline == "1 panne cette semaine, 14 min d'interruption au total."
            && mailable
                .sections
                .iter()
                .any(|section| section.title == "Autres moniteurs" && section.lines[0].starts_with("Site vitrine"))
    });

    Ok(())
}

#[laravel::test]
async fn each_site_reports_its_visits_and_only_connected_sites_report_cloudflare(
    app: Application,
) -> laravel::Result<()> {
    let clickhouse = TestClickhouse::start(&app).await;
    app.travel_to(at(NOW));
    let emails = mail::fake();
    let team = channel(ChannelType::Email, true, "equipe@example.test").await?;
    let (shop, _) = site_monitor("Boutique", &team).await?;
    let (blog, _) = site_monitor("Blog", &team).await?;
    visit(&clickhouse, &shop, 1, "/pricing", "2026-12-08T09:00:00Z", "google.com").await;
    visit(&clickhouse, &shop, 2, "/pricing", "2026-12-08T10:00:00Z", "google.com").await;
    visit(&clickhouse, &shop, 3, "/", "2026-12-09T10:00:00Z", "").await;
    visit(&clickhouse, &shop, 4, "/", "2026-12-01T10:00:00Z", "").await;
    insert_metrics(
        clickhouse.service.client(),
        shop.id.cast_unsigned(),
        1,
        &[
            metric("requests", "", 500),
            metric("visits", "", 120),
            metric("cache", "hit", 60),
            metric("cache", "miss", 20),
            metric("cache", "none", 300),
            metric("status", "5xx", 7),
            metric("action", "block", 4),
        ],
    )
    .await
    .unwrap();

    digest::send(&clickhouse.service).await?;

    emails.assert_sent_where::<MonitoringDigest>(|sent| {
        let mailable = sent.mailable();
        let section = |site: &Site| {
            mailable
                .sections
                .iter()
                .find(|section| section.title.starts_with(&site.name))
                .map(|section| section.lines.join("\n"))
                .unwrap_or_default()
        };
        let shop = section(&shop);
        let blog = section(&blog);

        mailable.title == "Pulsamet - Rapport hebdomadaire du 3 au 9 décembre"
            && shop.contains("Visites : 3 visites (+200 % par rapport à la semaine précédente).")
            && shop.contains("Pages les plus vues : /pricing (2 vues), / (1 vue).")
            && shop.contains("Première source : google.com (2 visites).")
            && shop.contains(
                "Cloudflare : 500 requêtes - 120 visites - 75 % servies par le cache - 4 événements bloqués - 7 erreurs 5xx.",
            )
            && blog.contains("Visites : 0 visite.")
            && !blog.contains("Cloudflare")
    });

    Ok(())
}

#[laravel::test]
async fn a_discord_channel_receives_one_embed_per_site(app: Application) -> laravel::Result<()> {
    let clickhouse = TestClickhouse::start(&app).await;
    let http = client::fake();
    let discord = create!(NotificationChannel {
        name: "Discord",
        kind: ChannelType::Discord,
        settings: (ChannelSettings {
            webhook_url: Some(DISCORD_URL.to_owned()),
            ..ChannelSettings::default()
        }),
        enabled: true,
        is_default: false,
        weekly_digest: true,
    })
    .await?;
    site_monitor("Boutique", &discord).await?;
    monitor("Sans site", &discord).await?;
    Monitor::factory().create().await?;

    digest::send(&clickhouse.service).await?;

    http.assert_sent_count(1);
    http.assert_sent(|request| {
        let body: serde_json::Value = request.json().unwrap_or_default();
        let embeds = body["embeds"].as_array().cloned().unwrap_or_default();
        let titles: Vec<&str> = embeds.iter().filter_map(|embed| embed["title"].as_str()).collect();
        request.url() == DISCORD_URL
            && titles.len() == 3
            && titles[0].starts_with("Rapport hebdomadaire du ")
            && titles[1].starts_with("Boutique (")
            && titles[2] == "Autres moniteurs"
            && embeds[0]["description"] == "Tout a fonctionné cette semaine."
            && embeds[2]["description"]
                .as_str()
                .is_some_and(|text| text.contains("**Sans site**"))
    });

    Ok(())
}

#[laravel::test]
async fn nothing_is_sent_without_an_active_monitor(app: Application) -> laravel::Result<()> {
    let clickhouse = TestClickhouse::start(&app).await;
    let emails = mail::fake();
    let team = channel(ChannelType::Email, true, "equipe@example.test").await?;
    let mut paused = monitor("En pause", &team).await?;
    update!(paused { enabled: false }).await?;

    digest::send(&clickhouse.service).await?;

    emails.assert_nothing_sent();

    Ok(())
}
