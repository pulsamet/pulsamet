mod support;

use app::ingestion;
use app::jobs::DeleteSiteEvents;
use app::models::{Site, User};
use laravel::queue;
use laravel::testing::prelude::*;
use pulsamet_collector::BotHit;
use support::{FIREFOX, TestClickhouse, page_url, pageview, pageview_from, site};

async fn collect(app: &Application, body: String) {
    app.post("/api/v1/p")
        .header("content-type", "text/plain")
        .header("user-agent", FIREFOX)
        .with_ip([198, 51, 100, 4])
        .body(body)
        .await
        .assert_status(202);
}

#[laravel::test]
async fn flushing_moves_buffered_events_to_clickhouse(app: Application) -> laravel::Result<()> {
    let clickhouse = TestClickhouse::start(&app).await;
    let site = site().await?;

    collect(&app, pageview(&site, &page_url(&site, "/"))).await;
    collect(&app, pageview(&site, &page_url(&site, "/pricing"))).await;

    assert_eq!(ingestion::flush(&clickhouse.service).await?, 2);
    assert_eq!(ingestion::flush(&clickhouse.service).await?, 0);

    assert_eq!(clickhouse.count(&format!("site_id = {}", site.id)).await, 2);
    let pending = laravel::db::query!("SELECT COUNT(*) FROM event_buffer WHERE flushed_at IS NULL")
        .scalar::<i64>()
        .await?;
    assert_eq!(pending, Some(0));
    assert!(Site::find_or_fail(site.id).await?.last_event_at.is_some());

    Ok(())
}

#[laravel::test]
async fn events_less_than_thirty_minutes_apart_share_a_visit_and_its_source(app: Application) -> laravel::Result<()> {
    let clickhouse = TestClickhouse::start(&app).await;
    let site = site().await?;

    collect(
        &app,
        pageview_from(
            &site,
            &page_url(&site, "/?utm_source=Newsletter"),
            Some("https://www.google.com/"),
        ),
    )
    .await;
    app.travel(20.minutes());
    collect(&app, pageview(&site, &page_url(&site, "/pricing"))).await;
    ingestion::flush(&clickhouse.service).await?;

    app.travel(31.minutes());
    collect(&app, pageview(&site, &page_url(&site, "/blog"))).await;
    ingestion::flush(&clickhouse.service).await?;

    assert_eq!(
        clickhouse
            .count("referrer_domain = 'google.com' AND utm_source = 'newsletter'")
            .await,
        2
    );
    assert_eq!(clickhouse.count("path = '/blog' AND referrer_domain = ''").await, 1);

    let distinct_visits: u64 = clickhouse
        .service
        .client()
        .query("SELECT uniqExact(visit_id) FROM events FINAL")
        .fetch_one()
        .await
        .unwrap();
    assert_eq!(distinct_visits, 2);

    Ok(())
}

#[laravel::test]
async fn arriving_through_a_campaign_starts_a_new_visit(app: Application) -> laravel::Result<()> {
    let clickhouse = TestClickhouse::start(&app).await;
    let site = site().await?;

    collect(&app, pageview(&site, &page_url(&site, "/"))).await;
    app.travel(10.minutes());
    collect(
        &app,
        pageview(&site, &page_url(&site, "/?utm_source=social&utm_campaign=acquisition")),
    )
    .await;
    app.travel(1.minutes());
    collect(&app, pageview(&site, &page_url(&site, "/films"))).await;
    ingestion::flush(&clickhouse.service).await?;

    assert_eq!(clickhouse.count("utm_campaign = 'acquisition'").await, 2);
    let distinct_visits: u64 = clickhouse
        .service
        .client()
        .query("SELECT uniqExact(visit_id) FROM events FINAL")
        .fetch_one()
        .await
        .unwrap();
    assert_eq!(distinct_visits, 2);

    Ok(())
}

#[laravel::test]
async fn a_failed_clickhouse_insert_keeps_events_buffered(app: Application) -> laravel::Result<()> {
    let clickhouse = TestClickhouse::start(&app).await;
    let site = site().await?;
    collect(&app, pageview(&site, &page_url(&site, "/"))).await;

    clickhouse
        .service
        .client()
        .query("DROP TABLE events")
        .execute()
        .await
        .unwrap();
    assert!(ingestion::flush(&clickhouse.service).await.is_err());

    let pending = laravel::db::query!("SELECT COUNT(*) FROM event_buffer WHERE flushed_at IS NULL")
        .scalar::<i64>()
        .await?;
    assert_eq!(pending, Some(1));

    Ok(())
}

#[laravel::test]
async fn pruning_forgets_old_salts_flushed_rows_and_stale_visits(app: Application) -> laravel::Result<()> {
    let clickhouse = TestClickhouse::start(&app).await;
    let site = site().await?;
    collect(&app, pageview(&site, &page_url(&site, "/"))).await;
    ingestion::flush(&clickhouse.service).await?;

    app.travel(3.days());
    ingestion::prune().await?;

    app.assert_database_count("event_buffer", 0).await;
    app.assert_database_count("visitor_states", 0).await;
    app.assert_database_count("visitor_salts", 0).await;

    Ok(())
}

#[laravel::test]
async fn expired_events_and_bot_hits_are_purged_after_the_retention_period(app: Application) -> laravel::Result<()> {
    let clickhouse = TestClickhouse::start(&app).await;
    let site = site().await?;
    let bot = BotHit {
        name: "Googlebot".to_owned(),
        path: "/old".to_owned(),
    };
    collect(&app, pageview(&site, &page_url(&site, "/old"))).await;
    ingestion::flush(&clickhouse.service).await?;
    ingestion::record_bot(site.id, &bot, [203, 0, 113, 7].into(), "Googlebot/2.1").await?;

    app.travel(91.days());
    collect(&app, pageview(&site, &page_url(&site, "/new"))).await;
    ingestion::flush(&clickhouse.service).await?;
    ingestion::record_bot(site.id, &bot, [203, 0, 113, 7].into(), "Googlebot/2.1").await?;

    ingestion::purge_expired(&clickhouse.service, 0).await?;
    assert_eq!(clickhouse.count("1").await, 2);

    ingestion::purge_expired(&clickhouse.service, 90).await?;
    assert_eq!(clickhouse.count("path = '/old'").await, 0);
    assert_eq!(clickhouse.count("path = '/new'").await, 1);
    app.assert_database_count("bot_hits", 1).await;

    Ok(())
}

#[laravel::test]
async fn deleting_a_site_queues_the_removal_of_its_events(app: Application) -> laravel::Result<()> {
    let site = site().await?;
    let admin = User::factory().admin().create().await?;
    let queue = queue::fake();

    app.delete(format!("/sites/{}", site.id))
        .acting_as(&admin)
        .await
        .assert_redirect();

    queue.assert_pushed_where::<DeleteSiteEvents>(|job| job.site_id == site.id);

    Ok(())
}

#[laravel::test]
async fn the_deletion_job_removes_only_that_sites_events(app: Application) -> laravel::Result<()> {
    let clickhouse = TestClickhouse::start(&app).await;
    let site = site().await?;
    let other = Site::factory().create().await?;
    collect(&app, pageview(&site, &page_url(&site, "/"))).await;
    collect(&app, pageview(&other, &page_url(&other, "/"))).await;
    ingestion::flush(&clickhouse.service).await?;

    app.job(DeleteSiteEvents { site_id: site.id }).await.assert_succeeded();

    assert_eq!(clickhouse.count(&format!("site_id = {}", site.id)).await, 0);
    assert_eq!(clickhouse.count(&format!("site_id = {}", other.id)).await, 1);

    Ok(())
}
