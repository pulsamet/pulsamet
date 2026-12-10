mod support;

use app::models::{
    ChannelSettings, ChannelType, Monitor, NotificationChannel, OutboxMessage, SiteAlert, SiteAlertKind,
    SiteIntegration,
};
use app::monitoring::site_alerts;
use laravel::db::Json;
use laravel::model::{create, update};
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use pulsamet_cloudflare::{MetricRow, insert_metrics};
use support::{TestClickhouse, site};

const NOW: &str = "2026-12-10T12:00:00Z";
const COVERED_UNTIL: &str = "2026-12-10T11:55:00Z";

fn at(value: &str) -> Timestamp {
    value.parse().unwrap()
}

fn row(when: &str, metric: &'static str, dimension: &str, value: u64) -> MetricRow {
    MetricRow {
        bucket: at(when).as_second(),
        dataset: "http",
        metric,
        dimension: dimension.to_owned(),
        value,
        estimated: false,
    }
}

async fn watched_site() -> laravel::Result<app::models::Site> {
    let site = site().await?;
    let channel = create!(NotificationChannel {
        name: "Webhook",
        kind: ChannelType::Webhook,
        settings: (ChannelSettings {
            webhook_url: Some("https://93.184.215.14/hooks/pulsamet".to_owned()),
            signing_secret: Some("whsec_test".to_owned()),
            ..ChannelSettings::default()
        }),
        enabled: true,
        is_default: false,
        weekly_digest: false,
    })
    .await?;
    let mut monitor = Monitor::factory().create().await?;
    update!(monitor { site_id: Some(site.id) }).await?;
    monitor.channels().attach(&channel).await?;

    let mut integration = SiteIntegration::factory()
        .for_(SiteIntegration::site, &site)
        .create()
        .await?;
    let mut datasets = integration.datasets.clone();
    datasets.http.covered_until = Some(at(COVERED_UNTIL).as_second());
    update!(integration {
        status: app::models::IntegrationStatus::Active,
        datasets: Json(datasets.0),
    })
    .await?;

    Ok(site)
}

async fn outbox(event: &str) -> laravel::Result<Vec<OutboxMessage>> {
    OutboxMessage::query()
        .filter(OutboxMessage::event_type.eq(event))
        .get()
        .await
}

#[laravel::test]
async fn visitor_errors_open_one_alert_and_are_not_repeated(app: Application) -> laravel::Result<()> {
    let clickhouse = TestClickhouse::start(&app).await;
    app.travel_to(at(NOW));
    let site = watched_site().await?;
    let mut rows = Vec::new();
    for bucket in ["2026-12-10T11:40:00Z", "2026-12-10T11:45:00Z", "2026-12-10T11:50:00Z"] {
        rows.push(row(bucket, "requests", "", 1000));
        rows.push(row(bucket, "status", "5xx", 100));
        rows.push(row(bucket, "status", "521", 90));
    }
    insert_metrics(clickhouse.service.client(), site.id as u64, 1, &rows)
        .await
        .unwrap();

    site_alerts::evaluate_all(&clickhouse.service).await?;
    site_alerts::evaluate_all(&clickhouse.service).await?;

    let alerts = SiteAlert::query()
        .filter(SiteAlert::site_id.eq(site.id) & SiteAlert::kind.eq(SiteAlertKind::VisitorErrors))
        .get()
        .await?;
    assert_eq!(alerts.len(), 1);
    let messages = outbox("site.errors").await?;
    assert_eq!(messages.len(), 1);
    assert!(
        messages[0].payload["lines"]
            .to_string()
            .contains("Vos moniteurs n'ont rien détecté.")
    );

    Ok(())
}

#[laravel::test]
async fn visitor_errors_resolve_once_they_fade_out(app: Application) -> laravel::Result<()> {
    let clickhouse = TestClickhouse::start(&app).await;
    app.travel_to(at(NOW));
    let site = watched_site().await?;
    create!(SiteAlert {
        site_id: site.id,
        kind: SiteAlertKind::VisitorErrors,
        opened_at: at("2026-12-10T11:00:00Z"),
        details: Json(serde_json::json!({})),
    })
    .await?;
    insert_metrics(
        clickhouse.service.client(),
        site.id as u64,
        1,
        &[
            row("2026-12-10T11:45:00Z", "requests", "", 1000),
            row("2026-12-10T11:45:00Z", "status", "5xx", 2),
        ],
    )
    .await
    .unwrap();

    site_alerts::evaluate_all(&clickhouse.service).await?;
    site_alerts::evaluate_all(&clickhouse.service).await?;

    let open = SiteAlert::query()
        .filter(SiteAlert::resolved_at.is_null())
        .count()
        .await?;
    assert_eq!(open, 0);
    assert_eq!(outbox("site.errors_resolved").await?.len(), 1);

    Ok(())
}
