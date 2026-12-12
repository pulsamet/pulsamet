#![allow(dead_code)]

use pulsamet_analytics::{Client, Config, EventRow, create_database, drop_database, migrate};
use std::future::Future;
use time::{Date, Month, OffsetDateTime, Time};
use uuid::Uuid;

pub const SITE: u64 = 1;

pub fn day(day: u8) -> Date {
    Date::from_calendar_date(2026, Month::January, day).unwrap()
}

pub fn at(day_of_month: u8, hour: u8, minute: u8, second: u8) -> OffsetDateTime {
    day(day_of_month)
        .with_time(Time::from_hms(hour, minute, second).unwrap())
        .assume_utc()
}

/// Exécute le test sur une base ClickHouse jetable, supprimée même si le test échoue.
pub async fn with_database<F, Fut>(test: F)
where
    F: FnOnce(Client) -> Fut,
    Fut: Future<Output = ()> + Send + 'static,
{
    let config = Config {
        url: "http://127.0.0.1:8123".into(),
        user: "pulsamet".into(),
        password: "password".into(),
        database: format!("pulsamet_test_{}", Uuid::new_v4().simple()),
    };
    create_database(&config).await.unwrap();
    let client = pulsamet_analytics::client(&config);
    migrate(&client).await.unwrap();

    let outcome = tokio::spawn(test(client)).await;
    drop_database(&config).await.unwrap();
    if let Err(error) = outcome {
        std::panic::resume_unwind(error.into_panic());
    }
}

pub struct Event(EventRow);

pub fn pageview(visit: u128, visitor: u64, path: &str, when: OffsetDateTime) -> Event {
    Event(EventRow {
        site_id: SITE,
        event_id: Uuid::new_v4(),
        visit_id: Uuid::from_u128(visit),
        visitor_key: visitor,
        occurred_at: when,
        received_at: when,
        kind: "pageview".into(),
        name: "pageview".into(),
        hostname: "example.com".into(),
        path: path.into(),
        query: String::new(),
        referrer_domain: String::new(),
        utm_source: String::new(),
        utm_medium: String::new(),
        utm_campaign: String::new(),
        utm_term: String::new(),
        utm_content: String::new(),
        device: "desktop".into(),
        browser: "Firefox".into(),
        browser_version: "121".into(),
        os: "Linux".into(),
        country: "FR".into(),
        language: "fr".into(),
        props: Vec::new(),
        from_server: false,
    })
}

pub fn custom(visit: u128, visitor: u64, name: &str, when: OffsetDateTime) -> Event {
    let mut event = pageview(visit, visitor, "/", when);
    event.0.kind = "custom".into();
    event.0.name = name.into();
    event
}

impl Event {
    pub fn site(mut self, site_id: u64) -> Self {
        self.0.site_id = site_id;
        self
    }

    pub fn referrer(mut self, domain: &str) -> Self {
        self.0.referrer_domain = domain.into();
        self
    }

    pub fn utm_source(mut self, source: &str) -> Self {
        self.0.utm_source = source.into();
        self
    }

    pub fn country(mut self, country: &str) -> Self {
        self.0.country = country.into();
        self
    }

    pub fn device(mut self, device: &str) -> Self {
        self.0.device = device.into();
        self
    }

    pub fn browser(mut self, browser: &str, version: &str, os: &str) -> Self {
        self.0.browser = browser.into();
        self.0.browser_version = version.into();
        self.0.os = os.into();
        self
    }

    pub fn prop(mut self, key: &str, value: &str) -> Self {
        self.0.props.push((key.into(), value.into()));
        self
    }

    pub fn row(self) -> EventRow {
        self.0
    }
}

pub fn rows(events: Vec<Event>) -> Vec<EventRow> {
    events.into_iter().map(Event::row).collect()
}

/// Quatre visites le 15 janvier 2026 (UTC, soit UTC+1 à Paris), trois visiteurs.
///
/// V1 (A, google.com) : /home, /pricing, /contact sur 300 s.
/// V2 (B, direct, US, mobile) : /home seule.
/// V3 (C, google.com) : /pricing puis l'événement `signup` 30 s plus tard.
/// V4 (A, news.com) : /home puis /blog 60 s plus tard.
pub fn reference_events() -> Vec<EventRow> {
    rows(vec![
        pageview(1, 10, "/home", at(15, 10, 0, 0)).referrer("google.com"),
        pageview(1, 10, "/pricing", at(15, 10, 2, 0)).referrer("google.com"),
        pageview(1, 10, "/contact", at(15, 10, 5, 0)).referrer("google.com"),
        pageview(2, 20, "/home", at(15, 11, 0, 0))
            .country("US")
            .device("mobile"),
        pageview(3, 30, "/pricing", at(15, 12, 0, 0)).referrer("google.com"),
        custom(3, 30, "signup", at(15, 12, 0, 30)).referrer("google.com"),
        pageview(4, 10, "/home", at(15, 14, 0, 0)).referrer("news.com"),
        pageview(4, 10, "/blog", at(15, 14, 1, 0)).referrer("news.com"),
    ])
}
