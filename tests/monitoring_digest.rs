mod support;

use app::mail::MonitoringDigest;
use app::models::{ChannelSettings, ChannelType, Monitor, MonitorIncident, NotificationChannel};
use app::monitoring::digest;
use laravel::mail;
use laravel::model::{create, update};
use laravel::testing::prelude::*;
use laravel::time::ToSpan;
use support::TestClickhouse;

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

async fn monitor(name: &str) -> laravel::Result<Monitor> {
    let mut monitor = Monitor::factory().create().await?;
    update!(monitor { name: name }).await?;

    Ok(monitor)
}

#[laravel::test]
async fn the_digest_goes_only_to_subscribed_email_channels(app: Application) -> laravel::Result<()> {
    let clickhouse = TestClickhouse::start(&app).await;
    let emails = mail::fake();
    let monitor = monitor("Site vitrine").await?;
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
    channel(ChannelType::Email, true, "equipe@example.test").await?;
    channel(ChannelType::Email, false, "autre@example.test").await?;
    channel(ChannelType::Slack, true, "slack@example.test").await?;

    digest::send(&clickhouse.service).await?;

    emails.assert_sent_times::<MonitoringDigest>(1);
    emails.assert_sent_where::<MonitoringDigest>(|sent| {
        let content = sent.mailable().lines.join("\n");
        sent.has_to("equipe@example.test")
            && content.contains("1 panne cette semaine, 14 min d'interruption au total.")
            && content.contains("Site vitrine")
    });

    Ok(())
}

#[laravel::test]
async fn nothing_is_sent_without_an_active_monitor(app: Application) -> laravel::Result<()> {
    let clickhouse = TestClickhouse::start(&app).await;
    let emails = mail::fake();
    let mut paused = monitor("En pause").await?;
    update!(paused { enabled: false }).await?;
    channel(ChannelType::Email, true, "equipe@example.test").await?;

    digest::send(&clickhouse.service).await?;

    emails.assert_nothing_sent();

    Ok(())
}
