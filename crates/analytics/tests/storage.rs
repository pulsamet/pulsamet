mod support;

use pulsamet_analytics::query::{Filters, Range, Scope, summary};
use pulsamet_analytics::{delete_events_before, delete_site_events, insert_events, migrate, query};
use support::*;

async fn pageviews(client: &pulsamet_analytics::Client, site_id: u64) -> u64 {
    let scope = Scope {
        site_id,
        range: Range {
            from: day(10),
            to: day(20),
            timezone: "UTC".into(),
        },
        filters: Filters::default(),
        engagement_events: Vec::new(),
    };
    summary(client, &scope).await.unwrap().pageviews
}

#[tokio::test]
async fn migrate_is_idempotent() {
    with_database(|client| async move {
        // with_database a déjà appliqué les migrations une fois.
        assert!(migrate(&client).await.unwrap().is_empty());
        assert!(migrate(&client).await.unwrap().is_empty());
    })
    .await;
}

#[tokio::test]
async fn deleting_a_site_keeps_the_other_sites() {
    with_database(|client| async move {
        let mut events = reference_events();
        events.extend(rows(vec![pageview(50, 500, "/x", at(15, 9, 0, 0)).site(2)]));
        insert_events(&client, &events).await.unwrap();

        delete_site_events(&client, 2).await.unwrap();

        assert_eq!(pageviews(&client, 2).await, 0);
        assert_eq!(pageviews(&client, SITE).await, 7);
    })
    .await;
}

#[tokio::test]
async fn retention_deletes_only_older_events() {
    with_database(|client| async move {
        insert_events(&client, &reference_events()).await.unwrap();

        delete_events_before(&client, at(15, 12, 0, 0)).await.unwrap();

        assert_eq!(pageviews(&client, SITE).await, 3);
    })
    .await;
}

#[tokio::test]
async fn active_visitors_only_counts_the_last_five_minutes() {
    with_database(|client| async move {
        let now = at(15, 12, 0, 0);
        let events = rows(vec![
            pageview(1, 10, "/a", at(15, 11, 59, 0)),
            pageview(2, 20, "/b", at(15, 11, 55, 30)),
            pageview(3, 30, "/c", at(15, 11, 54, 0)),
            pageview(4, 40, "/d", at(15, 12, 0, 1)),
        ]);
        insert_events(&client, &events).await.unwrap();

        assert_eq!(query::active_visitors(&client, SITE, now).await.unwrap(), 2);
    })
    .await;
}

#[tokio::test]
async fn active_visits_are_described_from_their_start() {
    with_database(|client| async move {
        let now = at(15, 12, 0, 0);
        let events = rows(vec![
            pageview(1, 10, "/landing", at(15, 11, 20, 0)),
            pageview(1, 10, "/pricing", at(15, 11, 58, 0)),
            pageview(2, 20, "/gone", at(15, 11, 50, 0)),
            pageview(3, 30, "/blog", at(15, 11, 59, 30)),
        ]);
        insert_events(&client, &events).await.unwrap();

        let visits = query::active_visits(&client, SITE, now, 10).await.unwrap();

        let described: Vec<_> = visits
            .iter()
            .map(|v| (v.entry_page.as_str(), v.exit_page.as_str(), v.pageviews))
            .collect();
        assert_eq!(described, [("/blog", "/blog", 1), ("/landing", "/pricing", 2)]);
        assert_eq!(visits[1].started_at, at(15, 11, 20, 0));
    })
    .await;
}

#[tokio::test]
async fn recent_events_are_newest_first() {
    with_database(|client| async move {
        let events = rows(vec![
            pageview(1, 10, "/old", at(15, 10, 0, 0)),
            custom(1, 10, "signup", at(15, 10, 5, 0)),
            pageview(2, 20, "/new", at(15, 10, 9, 0)),
        ]);
        insert_events(&client, &events).await.unwrap();

        let recent = query::recent_events(&client, SITE, 2).await.unwrap();

        let recent: Vec<_> = recent
            .iter()
            .map(|e| (e.kind.as_str(), e.name.as_str(), e.path.as_str()))
            .collect();
        assert_eq!(recent, [("pageview", "pageview", "/new"), ("custom", "signup", "/")]);
    })
    .await;
}

#[tokio::test]
async fn activity_per_minute_has_no_gaps() {
    with_database(|client| async move {
        let now = at(15, 12, 4, 30);
        let events = rows(vec![
            pageview(1, 10, "/a", at(15, 12, 0, 10)),
            pageview(1, 10, "/b", at(15, 12, 0, 50)),
            pageview(2, 20, "/c", at(15, 12, 3, 0)),
            custom(2, 20, "signup", at(15, 12, 3, 5)),
            pageview(3, 30, "/old", at(15, 11, 0, 0)),
        ]);
        insert_events(&client, &events).await.unwrap();

        let series = query::activity_per_minute(&client, SITE, now, 5).await.unwrap();

        let counts: Vec<_> = series.iter().map(|m| (m.pageviews, m.visitors)).collect();
        assert_eq!(counts, [(2, 1), (0, 0), (0, 0), (1, 1), (0, 0)]);
        assert_eq!(series[0].minute, at(15, 12, 0, 0));
        assert_eq!(series[4].minute, at(15, 12, 4, 0));
    })
    .await;
}
