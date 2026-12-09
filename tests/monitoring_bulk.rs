mod support;

use app::models::{Monitor, Site, SiteRole, User};
use laravel::model::update;
use laravel::testing::prelude::*;
use laravel::time::ToSpan;
use serde_json::json;
use support::{member, site};

async fn monitor_on(site: &Site) -> laravel::Result<Monitor> {
    let mut monitor = Monitor::factory().create().await?;
    update!(monitor { site_id: Some(site.id) }).await?;

    Ok(monitor)
}

async fn reload(monitor: &Monitor) -> laravel::Result<Monitor> {
    Ok(Monitor::find(monitor.id).await?.expect("monitor"))
}

struct Fixture {
    site: Site,
    manager: User,
    active: Monitor,
    manually_paused: Monitor,
    timed_pause: Monitor,
    elsewhere: Monitor,
}

async fn fixture() -> laravel::Result<Fixture> {
    let site = site().await?;
    let manager = member(&site, SiteRole::Manager).await?;
    let other_site = Site::factory().create().await?;

    let active = monitor_on(&site).await?;
    let mut manually_paused = monitor_on(&site).await?;
    app::monitoring::scheduler::pause(&mut manually_paused, None).await?;
    let mut timed_pause = monitor_on(&site).await?;
    app::monitoring::scheduler::pause(&mut timed_pause, Some(app::monitoring::now() + 10.minutes())).await?;
    let elsewhere = monitor_on(&other_site).await?;

    Ok(Fixture {
        site,
        manager,
        active,
        manually_paused,
        timed_pause,
        elsewhere,
    })
}

#[laravel::test]
async fn pausing_a_site_only_stops_its_active_monitors(app: Application) -> laravel::Result<()> {
    let fixture = fixture().await?;
    let path = format!("/sites/{}/monitor-pause", fixture.site.id);

    app.post(&path)
        .acting_as(&fixture.manager)
        .json(json!({}))
        .await
        .assert_invalid(&["minutes"]);

    app.post(&path)
        .acting_as(&fixture.manager)
        .json(json!({ "minutes": 60 }))
        .await
        .assert_redirect();

    let paused = reload(&fixture.active).await?;
    assert!(!paused.enabled);
    assert!(paused.paused_until.expect("paused_until") > app::monitoring::now() + 59.minutes());
    assert_eq!(reload(&fixture.manually_paused).await?.paused_until, None);
    assert!(reload(&fixture.elsewhere).await?.enabled);

    Ok(())
}

#[laravel::test]
async fn resuming_a_site_keeps_manual_pauses(app: Application) -> laravel::Result<()> {
    let fixture = fixture().await?;

    app.delete(format!("/sites/{}/monitor-pause", fixture.site.id))
        .acting_as(&fixture.manager)
        .await
        .assert_redirect();

    let resumed = reload(&fixture.timed_pause).await?;
    assert!(resumed.enabled);
    assert_eq!(resumed.paused_until, None);
    assert!(!reload(&fixture.manually_paused).await?.enabled);

    Ok(())
}

#[laravel::test]
async fn only_managers_of_the_site_may_pause_it(app: Application) -> laravel::Result<()> {
    let fixture = fixture().await?;
    let viewer = member(&fixture.site, SiteRole::Viewer).await?;
    let other_site = Site::factory().create().await?;
    let other_manager = member(&other_site, SiteRole::Manager).await?;
    let path = format!("/sites/{}/monitor-pause", fixture.site.id);

    app.post(&path)
        .acting_as(&viewer)
        .json(json!({ "minutes": 30 }))
        .await
        .assert_forbidden();
    app.post(&path)
        .acting_as(&other_manager)
        .json(json!({ "minutes": 30 }))
        .await
        .assert_not_found();
    app.delete(&path).acting_as(&viewer).await.assert_forbidden();
    app.delete(&path).acting_as(&other_manager).await.assert_not_found();

    assert!(reload(&fixture.active).await?.enabled);

    Ok(())
}

#[laravel::test]
async fn the_api_pauses_and_resumes_a_site(app: Application) -> laravel::Result<()> {
    let mut fixture = fixture().await?;
    let token = fixture.manager.regenerate_api_token().await?;
    let pause = format!("/api/v1/sites/{}/monitors/pause", fixture.site.id);
    let resume = format!("/api/v1/sites/{}/monitors/resume", fixture.site.id);

    app.post(&pause)
        .token(&token)
        .json(json!({}))
        .await
        .assert_invalid(&["minutes"]);

    app.post(&pause)
        .token(&token)
        .json(json!({ "minutes": 30 }))
        .await
        .assert_ok()
        .assert_json_path("data.paused", 1);
    assert!(!reload(&fixture.active).await?.enabled);
    assert!(reload(&fixture.elsewhere).await?.enabled);

    app.post(&resume)
        .token(&token)
        .await
        .assert_ok()
        .assert_json_path("data.resumed", 2);
    assert!(reload(&fixture.active).await?.enabled);
    assert!(!reload(&fixture.manually_paused).await?.enabled);

    let mut viewer = member(&fixture.site, SiteRole::Viewer).await?;
    let viewer_token = viewer.regenerate_api_token().await?;
    app.post(&pause)
        .token(&viewer_token)
        .json(json!({ "minutes": 30 }))
        .await
        .assert_forbidden();
    app.post(&resume).token(&viewer_token).await.assert_forbidden();

    Ok(())
}
