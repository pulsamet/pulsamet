mod support;

use app::models::{
    MaintenanceWindow, Monitor, MonitorIncident, MonitorState, Site, SiteIntegration, SiteMember, SiteRole, User,
};
use app::services::clickhouse::Clickhouse;
use laravel::db::{self, Json};
use laravel::model::{create, joined, update};
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use pulsamet_analytics::{Config, EventRow};
use pulsamet_cloudflare::{MetricRow, insert_metrics};
use support::{TestClickhouse, site};
use time::OffsetDateTime;

const NOW: &str = "2026-03-10T12:00:00Z";
const SECTIONS: [&str; 8] = [
    "overview",
    "realtime",
    "pages",
    "acquisition",
    "audience",
    "events",
    "sessions",
    "bots",
];

struct Seed<'a> {
    site: &'a Site,
    rows: Vec<EventRow>,
}

impl<'a> Seed<'a> {
    fn new(site: &'a Site) -> Self {
        Self { site, rows: Vec::new() }
    }

    fn pageview(self, visitor: u64, path: &str, when: &str) -> Self {
        self.event(visitor, "pageview", "pageview", path, when, |_| {})
    }

    fn pageview_from(self, visitor: u64, path: &str, when: &str, referrer: &str) -> Self {
        self.event(visitor, "pageview", "pageview", path, when, |row| {
            row.referrer_domain = referrer.to_owned();
        })
    }

    fn custom(self, visitor: u64, name: &str, when: &str, props: &[(&str, &str)]) -> Self {
        self.event(visitor, "custom", name, "/", when, |row| {
            row.props = props.iter().map(|(k, v)| ((*k).to_owned(), (*v).to_owned())).collect();
        })
    }

    fn event(
        mut self,
        visitor: u64,
        kind: &str,
        name: &str,
        path: &str,
        when: &str,
        customize: impl FnOnce(&mut EventRow),
    ) -> Self {
        let when = offset_date_time(when);
        let mut row = EventRow {
            site_id: self.site.id.cast_unsigned(),
            event_id: laravel::str::uuid(),
            visit_id: laravel::str::uuid(),
            visitor_key: visitor,
            occurred_at: when,
            received_at: when,
            kind: kind.to_owned(),
            name: name.to_owned(),
            hostname: self.site.domain.clone(),
            path: path.to_owned(),
            query: String::new(),
            referrer_domain: String::new(),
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
        customize(&mut row);
        self.rows.push(row);

        self
    }

    async fn insert(self, clickhouse: &TestClickhouse) {
        pulsamet_analytics::insert_events(clickhouse.service.client(), &self.rows)
            .await
            .unwrap();
    }
}

fn timestamp(value: &str) -> Timestamp {
    value.parse().unwrap()
}

fn offset_date_time(value: &str) -> OffsetDateTime {
    OffsetDateTime::from_unix_timestamp_nanos(timestamp(value).as_nanosecond()).unwrap()
}

async fn owner(site: &Site) -> laravel::Result<User> {
    Ok(site.members().first().await?.expect("a manager"))
}

async fn tokyo_site() -> laravel::Result<Site> {
    let mut site = site().await?;
    update!(site { timezone: "Asia/Tokyo" }).await?;

    Ok(site)
}

#[laravel::test]
async fn guests_are_sent_to_the_login_page(app: Application) -> laravel::Result<()> {
    let site = site().await?;

    for section in SECTIONS {
        app.get(format!("/sites/{}/{section}", site.id))
            .await
            .assert_redirect_to("/login");
    }

    Ok(())
}

#[laravel::test]
async fn another_accounts_site_is_not_found(app: Application) -> laravel::Result<()> {
    let site = site().await?;
    let stranger = User::factory().create().await?;

    for section in SECTIONS {
        app.get(format!("/sites/{}/{section}", site.id))
            .acting_as(&stranger)
            .await
            .assert_not_found();
    }

    Ok(())
}

#[laravel::test]
async fn showing_a_site_redirects_to_its_overview(app: Application) -> laravel::Result<()> {
    let site = site().await?;

    app.get(format!("/sites/{}", site.id))
        .acting_as(&owner(&site).await?)
        .await
        .assert_redirect_to(format!("/sites/{}/overview", site.id));

    Ok(())
}

#[laravel::test]
async fn the_overview_compares_the_period_with_the_previous_one(app: Application) -> laravel::Result<()> {
    let clickhouse = TestClickhouse::start(&app).await;
    let site = site().await?;
    app.travel_to(timestamp(NOW));

    Seed::new(&site)
        .pageview_from(1, "/pricing", "2026-03-09T10:00:00Z", "google.com")
        .pageview(1, "/docs", "2026-03-09T10:01:00Z")
        .pageview(2, "/pricing", "2026-03-10T09:00:00Z")
        .pageview(3, "/pricing", "2026-02-25T09:00:00Z")
        .insert(&clickhouse)
        .await;

    app.get(format!("/sites/{}/overview?period=7d", site.id))
        .acting_as(&owner(&site).await?)
        .await
        .assert_inertia()
        .component("Dashboard/Overview")
        .equals("site.id", site.id)
        .equals("period.key", "7d")
        .equals("period.from", "2026-03-04")
        .equals("period.to", "2026-03-10")
        .equals("period.previousFrom", "2026-02-25")
        .equals("period.previousTo", "2026-03-03")
        .equals("period.interval", "day")
        .missing("stats")
        .load_deferred_props()
        .await
        .equals("stats.summary.current.pageviews", 3)
        .equals("stats.summary.current.uniqueVisitors", 2)
        .equals("stats.summary.current.uniqueVisitorsIsDailySum", true)
        .equals("stats.summary.previous.pageviews", 1)
        .has_count("stats.timeseries.current", 7)
        .has_count("stats.timeseries.previous", 7)
        .equals("stats.pages.0.value", "/pricing")
        .equals("stats.pages.0.pageviews", 2)
        .equals("stats.sources.0.value", "Direct")
        .equals("stats.sources.0.visitors", 2);

    Ok(())
}

#[laravel::test]
async fn the_overview_shows_the_outages_of_its_own_site_only(app: Application) -> laravel::Result<()> {
    let _clickhouse = TestClickhouse::start(&app).await;
    let site = site().await?;
    let other = Site::factory().create().await?;
    app.travel_to(timestamp(NOW));

    let mut down = Monitor::factory().create().await?;
    update!(down {
        site_id: Some(site.id),
        state: MonitorState::Down
    })
    .await?;
    create!(MonitorIncident {
        monitor_id: down.id,
        first_failure_at: timestamp("2026-03-10T10:00:00Z"),
        confirmed_at: timestamp("2026-03-10T10:02:00Z"),
        error_category: "timeout",
        attempts: 3,
        down_notified: true,
        imported: false,
    })
    .await?;
    let mut elsewhere = Monitor::factory().create().await?;
    update!(elsewhere {
        site_id: Some(other.id),
        state: MonitorState::Down
    })
    .await?;

    app.get(format!("/sites/{}/overview?period=7d", site.id))
        .acting_as(&owner(&site).await?)
        .await
        .assert_inertia()
        .has_count("downMonitors", 1)
        .equals("downMonitors.0.id", down.id.to_string())
        .equals("downMonitors.0.since", "2026-03-10T10:02:00Z")
        .has_count("outages", 1)
        .equals("outages.0.monitorName", down.name.as_str())
        .equals("outages.0.startedAt", "2026-03-10T10:02:00")
        .equals("outages.0.endedAt", serde_json::Value::Null);

    Ok(())
}

#[laravel::test]
async fn a_filter_restricts_every_figure(app: Application) -> laravel::Result<()> {
    let clickhouse = TestClickhouse::start(&app).await;
    let site = site().await?;
    app.travel_to(timestamp(NOW));

    Seed::new(&site)
        .pageview_from(1, "/pricing", "2026-03-10T08:00:00Z", "google.com")
        .pageview(2, "/pricing", "2026-03-10T09:00:00Z")
        .pageview(3, "/docs", "2026-03-10T10:00:00Z")
        .insert(&clickhouse)
        .await;
    let user = owner(&site).await?;

    app.get(format!("/sites/{}/overview?period=today", site.id))
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals("period.interval", "hour")
        .load_deferred_props()
        .await
        .equals("stats.summary.current.pageviews", 3);

    app.get(format!("/sites/{}/overview?period=today&source=Direct", site.id))
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals("filters.source", "Direct")
        .load_deferred_props()
        .await
        .equals("stats.summary.current.pageviews", 2)
        .has_count("stats.pages", 2);

    Ok(())
}

#[laravel::test]
async fn acquisition_lists_utm_terms_and_filters_on_a_campaign(app: Application) -> laravel::Result<()> {
    let clickhouse = TestClickhouse::start(&app).await;
    let site = site().await?;
    app.travel_to(timestamp(NOW));

    let campaign = |campaign: &'static str, term: &'static str| {
        move |row: &mut EventRow| {
            row.utm_source = "newsletter".to_owned();
            row.utm_campaign = campaign.to_owned();
            row.utm_term = term.to_owned();
        }
    };
    Seed::new(&site)
        .event(
            1,
            "pageview",
            "pageview",
            "/",
            "2026-03-10T08:00:00Z",
            campaign("noel", "cinema"),
        )
        .event(
            2,
            "pageview",
            "pageview",
            "/",
            "2026-03-10T09:00:00Z",
            campaign("noel", "series"),
        )
        .event(
            3,
            "pageview",
            "pageview",
            "/",
            "2026-03-10T10:00:00Z",
            campaign("soldes", ""),
        )
        .pageview(4, "/", "2026-03-10T11:00:00Z")
        .insert(&clickhouse)
        .await;
    let user = owner(&site).await?;

    app.get(format!("/sites/{}/acquisition?period=today", site.id))
        .acting_as(&user)
        .await
        .assert_inertia()
        .load_deferred_props()
        .await
        .has_count("stats.utmCampaigns", 2)
        .has_count("stats.utmTerms", 2);

    app.get(format!("/sites/{}/acquisition?period=today&utm_campaign=noel", site.id))
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals("filters.utm_campaign", "noel")
        .load_deferred_props()
        .await
        .has_count("stats.utmCampaigns", 1)
        .equals("stats.utmSources.0.visitors", 2);

    Ok(())
}

#[laravel::test]
async fn a_visit_can_be_followed_page_by_page(app: Application) -> laravel::Result<()> {
    let clickhouse = TestClickhouse::start(&app).await;
    let site = site().await?;
    let other_site = Site::factory().create().await?;
    owner(&site)
        .await?
        .sites()
        .attach((&other_site, joined!(SiteMember { role: SiteRole::Viewer })))
        .await?;
    app.travel_to(timestamp(NOW));

    let visit = laravel::str::uuid();
    let in_visit = move |row: &mut EventRow| row.visit_id = visit;
    Seed::new(&site)
        .event(1, "pageview", "pageview", "/home", "2026-03-10T08:00:00Z", in_visit)
        .event(1, "custom", "signup", "/home", "2026-03-10T08:01:00Z", move |row| {
            in_visit(row);
            row.props = vec![("plan".to_owned(), "pro".to_owned())];
        })
        .pageview(1, "/docs", "2026-03-10T09:00:00Z")
        .pageview(2, "/blog", "2026-03-10T10:00:00Z")
        .insert(&clickhouse)
        .await;
    let user = owner(&site).await?;

    app.get(format!("/sites/{}/sessions?period=today", site.id))
        .acting_as(&user)
        .await
        .assert_inertia()
        .load_deferred_props()
        .await
        .has_count("stats.visits", 1)
        .equals("stats.visits.0.id", visit.to_string())
        .equals("stats.visits.0.customEvents", 1)
        .equals("stats.instantCount", 2);

    app.get(format!("/sites/{}/sessions?period=today&instant=true", site.id))
        .acting_as(&user)
        .await
        .assert_inertia()
        .load_deferred_props()
        .await
        .has_count("stats.visits", 3)
        .equals("stats.hasMore", false);

    app.get(format!("/sites/{}/sessions/{visit}", site.id))
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals("journey.events.0.path", "/home")
        .equals("journey.events.1.name", "signup")
        .equals("journey.events.1.props.0.value", "pro")
        .has_count("journey.sameDayVisits", 2);

    app.get(format!("/sites/{}/sessions/{visit}", other_site.id))
        .acting_as(&user)
        .await
        .assert_not_found();
    app.get(format!("/sites/{}/sessions/not-a-session", site.id))
        .acting_as(&user)
        .await
        .assert_not_found();

    Ok(())
}

#[laravel::test]
async fn page_parameters_are_shown_without_splitting_the_page_statistics(app: Application) -> laravel::Result<()> {
    let clickhouse = TestClickhouse::start(&app).await;
    let site = site().await?;
    app.travel_to(timestamp(NOW));

    let visit = laravel::str::uuid();
    let mut seed = Seed::new(&site).pageview(2, "/listes", "2026-03-10T10:00:00Z");
    for (query, when) in [
        ("scope=mine", "2026-03-10T08:00:00Z"),
        ("scope=mine", "2026-03-10T08:01:00Z"),
        ("scope=all", "2026-03-10T08:02:00Z"),
    ] {
        seed = seed.event(1, "pageview", "pageview", "/listes", when, move |row| {
            row.visit_id = visit;
            row.query = query.to_owned();
        });
    }
    seed.insert(&clickhouse).await;
    let user = owner(&site).await?;

    app.get(format!("/sites/{}/pages?period=today", site.id))
        .acting_as(&user)
        .await
        .assert_inertia()
        .load_deferred_props()
        .await
        .has_count("stats.top", 1)
        .equals("stats.top.0.value", "/listes")
        .equals("stats.top.0.pageviews", 4)
        .has_count("stats.withQuery", 2)
        .equals("stats.withQuery.0.value", "/listes?scope=mine")
        .equals("stats.withQuery.0.pageviews", 2);

    app.get(format!("/sites/{}/sessions/{visit}", site.id))
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals("journey.events.0.path", "/listes")
        .equals("journey.events.0.query", "scope=mine")
        .equals("journey.events.2.query", "scope=all");

    Ok(())
}

#[laravel::test]
async fn the_instant_sessions_of_the_period_can_be_cleared(app: Application) -> laravel::Result<()> {
    let clickhouse = TestClickhouse::start(&app).await;
    let site = site().await?;
    app.travel_to(timestamp(NOW));

    let visit = laravel::str::uuid();
    Seed::new(&site)
        .event(1, "pageview", "pageview", "/home", "2026-03-10T08:00:00Z", move |row| {
            row.visit_id = visit
        })
        .event(1, "pageview", "pageview", "/docs", "2026-03-10T08:02:00Z", move |row| {
            row.visit_id = visit
        })
        .pageview(1, "/blog", "2026-03-10T09:00:00Z")
        .pageview(2, "/blog", "2026-03-10T10:00:00Z")
        .insert(&clickhouse)
        .await;
    let path = format!("/sites/{}/instant-sessions?period=today", site.id);

    let intruder = User::factory().create().await?;
    app.delete(&path).acting_as(&intruder).await.assert_not_found();

    let user = owner(&site).await?;
    app.delete(&path).acting_as(&user).await.assert_redirect();

    app.get(format!("/sites/{}/sessions?period=today&instant=true", site.id))
        .acting_as(&user)
        .await
        .assert_inertia()
        .load_deferred_props()
        .await
        .has_count("stats.visits", 1)
        .equals("stats.visits.0.id", visit.to_string())
        .equals("stats.instantCount", 0);

    Ok(())
}

#[laravel::test]
async fn the_audience_can_be_narrowed_to_a_browser_version(app: Application) -> laravel::Result<()> {
    let clickhouse = TestClickhouse::start(&app).await;
    let site = site().await?;
    app.travel_to(timestamp(NOW));

    Seed::new(&site)
        .pageview(1, "/", "2026-03-10T08:00:00Z")
        .pageview(2, "/", "2026-03-10T09:00:00Z")
        .event(3, "pageview", "pageview", "/", "2026-03-10T10:00:00Z", |row| {
            row.browser = "Chrome".to_owned();
            row.browser_version = "131".to_owned();
        })
        .insert(&clickhouse)
        .await;
    let user = owner(&site).await?;

    app.get(format!("/sites/{}/audience?period=today", site.id))
        .acting_as(&user)
        .await
        .assert_inertia()
        .load_deferred_props()
        .await
        .equals("stats.browserVersions.0.value", "Firefox 121")
        .equals("stats.browserVersions.1.value", "Chrome 131");

    app.get(format!(
        "/sites/{}/audience?period=today&browser_version=Chrome%20131",
        site.id
    ))
    .acting_as(&user)
    .await
    .assert_inertia()
    .equals("filters.browser_version", "Chrome 131")
    .load_deferred_props()
    .await
    .has_count("stats.browsers", 1)
    .equals("stats.browsers.0.value", "Chrome");

    Ok(())
}

#[laravel::test]
async fn yesterday_follows_the_sites_timezone(app: Application) -> laravel::Result<()> {
    let clickhouse = TestClickhouse::start(&app).await;
    let site = tokyo_site().await?;
    app.travel_to(timestamp(NOW));

    Seed::new(&site)
        .pageview(1, "/yesterday-in-tokyo", "2026-03-09T10:00:00Z")
        .pageview(2, "/today-in-tokyo", "2026-03-09T16:00:00Z")
        .pageview(3, "/today-in-utc", "2026-03-10T11:00:00Z")
        .insert(&clickhouse)
        .await;

    app.get(format!("/sites/{}/pages?period=yesterday", site.id))
        .acting_as(&owner(&site).await?)
        .await
        .assert_inertia()
        .equals("period.from", "2026-03-09")
        .equals("period.to", "2026-03-09")
        .load_deferred_props()
        .await
        .has_count("stats.top", 1)
        .equals("stats.top.0.value", "/yesterday-in-tokyo");

    Ok(())
}

#[laravel::test]
async fn bots_are_summarised_over_the_period_in_the_sites_timezone(app: Application) -> laravel::Result<()> {
    let site = tokyo_site().await?;
    app.travel_to(timestamp(NOW));

    let firefox = "Mozilla/5.0 (X11; Linux x86_64; rv:128.0) Gecko/20100101 Firefox/128.0";
    for (bot, path, ip, user_agent, at) in [
        ("Googlebot", "/docs", Some("66.249.66.1"), None, "2026-03-09T10:00:00Z"),
        (
            "Googlebot",
            "/pricing",
            Some("66.249.66.1"),
            None,
            "2026-03-09T11:00:00Z",
        ),
        ("Googlebot", "/docs", Some("66.249.66.2"), None, "2026-03-09T12:00:00Z"),
        (
            "HeadlessChrome",
            "/docs",
            Some("66.249.66.1"),
            None,
            "2026-03-09T13:00:00Z",
        ),
        (
            "Sans interaction",
            "/docs",
            Some("198.51.100.4"),
            Some(firefox),
            "2026-03-09T13:30:00Z",
        ),
        (
            "Googlebot",
            "/too-late",
            Some("66.249.66.1"),
            None,
            "2026-03-09T16:00:00Z",
        ),
    ] {
        let (site_id, at) = (site.id, timestamp(at));
        laravel::db::query!(
            "INSERT INTO bot_hits (site_id, bot, path, ip, user_agent, occurred_at)
            VALUES ({site_id}, {bot}, {path}, {ip}, {user_agent}, {at})"
        )
        .insert()
        .await?;
    }

    app.get(format!("/sites/{}/bots?period=yesterday", site.id))
        .acting_as(&owner(&site).await?)
        .await
        .assert_inertia()
        .component("Dashboard/Bots")
        .load_deferred_props()
        .await
        .equals("stats.hits", 5)
        .has_count("stats.bots", 3)
        .equals("stats.bots.0.name", "Googlebot")
        .equals("stats.bots.0.hits", 3)
        .equals("stats.bots.0.pages", 2)
        .equals("stats.pages.0.path", "/docs")
        .equals("stats.pages.0.hits", 4)
        .has_count("stats.addresses", 3)
        .equals("stats.addresses.0.ip", "66.249.66.1")
        .equals("stats.addresses.0.bots", "Googlebot, HeadlessChrome")
        .equals("stats.addresses.0.hits", 3)
        .equals("stats.recent.0.bot", "Sans interaction")
        .equals("stats.recent.0.ip", "198.51.100.4")
        .equals("stats.recent.0.userAgent", firefox)
        .equals("stats.recent.1.ip", "66.249.66.1")
        .equals("stats.recent.1.userAgent", serde_json::Value::Null);

    Ok(())
}

#[laravel::test]
async fn unusable_periods_fall_back_and_custom_ranges_are_capped(app: Application) -> laravel::Result<()> {
    let _clickhouse = TestClickhouse::start(&app).await;
    let site = site().await?;
    app.travel_to(timestamp(NOW));
    let user = owner(&site).await?;
    let url = format!("/sites/{}/overview", site.id);

    app.get(format!("{url}?period=forever"))
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals("period.key", "30d")
        .equals("period.from", "2026-02-09");

    app.get(format!("{url}?period=custom&from=2026-03-09"))
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals("period.key", "30d");

    app.get(format!("{url}?period=custom&from=2020-01-01&to=2026-03-10"))
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals("period.key", "custom")
        .equals("period.from", "2025-03-10")
        .equals("period.to", "2026-03-10");

    app.get(format!("{url}?period=custom&from=2026-03-05&to=2026-03-01"))
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals("period.from", "2026-03-01")
        .equals("period.to", "2026-03-05");

    Ok(())
}

#[laravel::test]
async fn the_events_page_lists_custom_events_and_the_properties_of_one(app: Application) -> laravel::Result<()> {
    let clickhouse = TestClickhouse::start(&app).await;
    let site = site().await?;
    app.travel_to(timestamp(NOW));

    Seed::new(&site)
        .pageview(1, "/", "2026-03-10T08:00:00Z")
        .custom(1, "signup", "2026-03-10T08:05:00Z", &[("plan", "pro")])
        .custom(2, "signup", "2026-03-10T09:00:00Z", &[("plan", "free")])
        .custom(2, "download", "2026-03-10T09:05:00Z", &[])
        .insert(&clickhouse)
        .await;

    app.get(format!("/sites/{}/events?event=signup", site.id))
        .acting_as(&owner(&site).await?)
        .await
        .assert_inertia()
        .component("Dashboard/Events")
        .equals("event", "signup")
        .load_deferred_props()
        .await
        .has_count("stats.events", 2)
        .equals("stats.events.0.name", "signup")
        .equals("stats.events.0.occurrences", 2)
        .equals("stats.events.0.visitors", 2)
        .has_count("stats.properties", 2)
        .contains(
            "stats.properties",
            json!({ "key": "plan", "value": "pro", "occurrences": 1, "keyOccurrences": 2, "keyValues": 2 }),
        )
        .has_count("stats.occurrences", 2)
        .equals("stats.occurrences.0.path", "/")
        .equals("stats.occurrences.0.props.0.value", "free");

    Ok(())
}

#[laravel::test]
async fn realtime_counts_visitors_active_in_the_last_five_minutes(app: Application) -> laravel::Result<()> {
    let clickhouse = TestClickhouse::start(&app).await;
    let site = site().await?;
    app.travel_to(timestamp(NOW));

    let visit = laravel::str::uuid();
    Seed::new(&site)
        .event(
            1,
            "pageview",
            "pageview",
            "/pricing",
            "2026-03-10T11:30:00Z",
            move |row| {
                row.visit_id = visit;
                row.referrer_domain = "google.com".to_owned();
                row.country = "BE".to_owned();
            },
        )
        .event(1, "pageview", "pageview", "/docs", "2026-03-10T11:59:00Z", move |row| {
            row.visit_id = visit;
            row.referrer_domain = "google.com".to_owned();
            row.country = "BE".to_owned();
        })
        .event(
            1,
            "custom",
            "inscription",
            "/docs",
            "2026-03-10T11:59:30Z",
            move |row| {
                row.visit_id = visit;
                row.referrer_domain = "google.com".to_owned();
                row.country = "BE".to_owned();
                row.from_server = true;
            },
        )
        .pageview(2, "/docs", "2026-03-10T11:57:00Z")
        .pageview(3, "/old", "2026-03-10T11:40:00Z")
        .pageview(4, "/yesterday", "2026-03-09T11:45:00Z")
        .insert(&clickhouse)
        .await;

    let response = app
        .get(format!("/sites/{}/realtime", site.id))
        .acting_as(&owner(&site).await?)
        .await;
    let page = response.assert_inertia();
    page.component("Dashboard/Realtime").missing("realtime");

    page.load_deferred_props()
        .await
        .equals("realtime.activeVisitors", 2)
        .has_count("realtime.visitors", 2)
        .equals("realtime.visitors.0.id", visit.to_string())
        .equals("realtime.visitors.0.entryPage", "/pricing")
        .equals("realtime.visitors.0.currentPage", "/docs")
        .equals("realtime.visitors.0.pageviews", 2)
        .equals("realtime.topPages.0.value", "/docs")
        .equals("realtime.topPages.0.visitors", 2)
        .equals("realtime.topSources.0.value", "Direct")
        .equals("realtime.topSources.1.value", "google.com")
        .has_count("realtime.topCountries", 2)
        .has_count("realtime.perMinute", 30)
        .equals("realtime.perMinute.14.previousPageviews", 1)
        .equals("realtime.recentEvents.0.name", "inscription")
        .equals("realtime.recentEvents.0.fromServer", true)
        .equals("realtime.recentEvents.0.visitId", visit.to_string());

    Ok(())
}

#[laravel::test]
async fn realtime_can_be_refreshed_on_its_own(app: Application) -> laravel::Result<()> {
    let clickhouse = TestClickhouse::start(&app).await;
    let site = site().await?;
    app.travel_to(timestamp(NOW));

    Seed::new(&site)
        .pageview(1, "/", "2026-03-10T11:59:00Z")
        .insert(&clickhouse)
        .await;

    app.get(format!("/sites/{}/realtime", site.id))
        .acting_as(&owner(&site).await?)
        .await
        .assert_inertia()
        .reload_only(&["realtime"])
        .await
        .equals("realtime.activeVisitors", 1)
        .missing("site");

    Ok(())
}

#[laravel::test]
async fn an_unreachable_clickhouse_renders_the_page_with_an_unavailable_state(app: Application) -> laravel::Result<()> {
    app.swap(Clickhouse::new(Config {
        url: "http://127.0.0.1:1".into(),
        user: "pulsamet".into(),
        password: "password".into(),
        database: "pulsamet".into(),
    }));
    let site = site().await?;
    let user = owner(&site).await?;

    for section in SECTIONS.into_iter().filter(|section| *section != "bots") {
        let page = app
            .get(format!("/sites/{}/{section}", site.id))
            .acting_as(&user)
            .await
            .assert_inertia();
        let loaded = page.load_deferred_props().await;

        let prop = if section == "realtime" { "realtime" } else { "stats" };
        loaded.equals(&format!("{prop}.unavailable"), true);
    }

    Ok(())
}

#[laravel::test]
async fn an_outage_during_a_planned_maintenance_does_not_flag_the_site(app: Application) -> laravel::Result<()> {
    let _clickhouse = TestClickhouse::start(&app).await;
    let site = site().await?;
    app.travel_to(timestamp(NOW));

    let mut monitor = Monitor::factory().create().await?;
    update!(monitor {
        site_id: Some(site.id),
        state: MonitorState::Down
    })
    .await?;
    let window = create!(MaintenanceWindow {
        title: "Migration",
        kind: "once",
        timezone: "UTC",
        starts_at: Some(civil("2026-03-10T11:00:00")),
        ends_at: Some(civil("2026-03-10T13:00:00")),
        weekdays: Json(Vec::<i8>::new()),
        active: true,
    })
    .await?;
    let (window_id, monitor_id) = (window.id, monitor.id);
    db::query!(
        "INSERT INTO monitor_maintenance_targets (maintenance_window_id, monitor_id) VALUES ({window_id}, {monitor_id})"
    )
    .insert()
    .await?;

    app.get(format!("/sites/{}/overview?period=7d", site.id))
        .acting_as(&owner(&site).await?)
        .await
        .assert_inertia()
        .has_count("downMonitors", 0)
        .has_count("maintenance", 1)
        .equals("maintenance.0.title", "Migration")
        .equals("maintenance.0.startedAt", "2026-03-10T11:00:00")
        .equals("maintenance.0.endedAt", "2026-03-10T13:00:00")
        .equals("sites.0.monitoring", "up");

    Ok(())
}

fn cloudflare_row(when: &str, metric: &'static str, dimension: &str, value: u64) -> MetricRow {
    MetricRow {
        bucket: timestamp(when).as_second(),
        dataset: "http",
        metric,
        dimension: dimension.to_owned(),
        value,
        estimated: false,
    }
}

#[laravel::test]
async fn the_overview_overlays_cloudflare_errors_and_the_script_coverage(app: Application) -> laravel::Result<()> {
    let clickhouse = TestClickhouse::start(&app).await;
    let site = site().await?;
    app.travel_to(timestamp(NOW));
    SiteIntegration::factory()
        .for_(SiteIntegration::site, &site)
        .create()
        .await?;

    Seed::new(&site)
        .pageview(1, "/", "2026-03-05T10:00:00Z")
        .pageview(2, "/", "2026-03-09T10:00:00Z")
        .pageview(3, "/", "2026-03-09T11:00:00Z")
        .insert(&clickhouse)
        .await;
    insert_metrics(
        clickhouse.service.client(),
        site.id as u64,
        1,
        &[
            cloudflare_row("2026-03-09T00:00:00Z", "visits", "", 8),
            cloudflare_row("2026-03-09T10:00:00Z", "requests", "", 100),
            cloudflare_row("2026-03-09T10:00:00Z", "status", "5xx", 12),
            cloudflare_row("2026-03-10T10:00:00Z", "requests", "", 1000),
            cloudflare_row("2026-03-10T10:00:00Z", "status", "5xx", 12),
        ],
    )
    .await
    .unwrap();

    app.get(format!("/sites/{}/overview?period=7d", site.id))
        .acting_as(&owner(&site).await?)
        .await
        .assert_inertia()
        .load_deferred_props()
        .await
        .has_count("stats.cloudflare.errors", 1)
        .equals("stats.cloudflare.errors.0.bucket", "2026-03-09T00:00:00")
        .equals("stats.cloudflare.errors.0.count", 12)
        .equals("stats.cloudflare.coverage.ratio", 0.25)
        .equals("stats.cloudflare.coverage.since", "2026-03-09");

    Ok(())
}

fn civil(value: &str) -> laravel::time::civil::DateTime {
    value.parse().expect("valid civil datetime")
}
