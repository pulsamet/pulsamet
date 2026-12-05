mod support;

use pulsamet_analytics::query::{
    Dimension, Filters, Interval, PageList, Range, Scope, breakdown, custom_events, delete_instant_visits,
    event_occurrences, event_properties, instant_visits_count, pages, summary, timeseries, visit, visit_events,
    visitor_visits, visits,
};
use pulsamet_analytics::{Error, insert_events, server_usage};
use support::*;

fn scope(from: u8, to: u8, timezone: &str) -> Scope {
    Scope {
        site_id: SITE,
        range: Range {
            from: day(from),
            to: day(to),
            timezone: timezone.into(),
        },
        filters: Filters::default(),
        engagement_events: vec!["signup".into()],
    }
}

#[tokio::test]
async fn summary_matches_the_reference_dataset() {
    with_database(|client| async move {
        insert_events(&client, &reference_events()).await.unwrap();

        let result = summary(&client, &scope(15, 15, "UTC")).await.unwrap();

        assert_eq!(result.unique_visitors, 3);
        assert!(!result.unique_visitors_is_daily_sum);
        assert_eq!(result.visits, 4);
        assert_eq!(result.pageviews, 7);
        assert_eq!(result.bounce_rate, 25.0);
        assert_eq!(result.avg_visit_duration_seconds, 97.5);
    })
    .await;
}

#[tokio::test]
async fn multi_day_ranges_flag_the_visitor_total_as_a_daily_sum() {
    with_database(|client| async move {
        insert_events(&client, &reference_events()).await.unwrap();

        let result = summary(&client, &scope(14, 16, "UTC")).await.unwrap();

        assert!(result.unique_visitors_is_daily_sum);
        assert_eq!(result.visits, 4);
    })
    .await;
}

#[tokio::test]
async fn summary_of_an_empty_period_is_zero() {
    with_database(|client| async move {
        let result = summary(&client, &scope(15, 15, "UTC")).await.unwrap();

        assert_eq!(result.visits, 0);
        assert_eq!(result.bounce_rate, 0.0);
        assert_eq!(result.avg_visit_duration_seconds, 0.0);
    })
    .await;
}

#[tokio::test]
async fn engagement_events_cancel_the_bounce() {
    with_database(|client| async move {
        insert_events(&client, &reference_events()).await.unwrap();
        let mut without_engagement = scope(15, 15, "UTC");
        without_engagement.engagement_events.clear();

        let result = summary(&client, &without_engagement).await.unwrap();

        assert_eq!(result.bounce_rate, 50.0);
    })
    .await;
}

#[tokio::test]
async fn events_are_counted_in_the_site_time_zone() {
    with_database(|client| async move {
        let late = pageview(9, 90, "/late", at(15, 23, 30, 0));
        insert_events(&client, &rows(vec![late])).await.unwrap();

        let paris_next_day = summary(&client, &scope(16, 16, "Europe/Paris")).await.unwrap();
        let paris_same_day = summary(&client, &scope(15, 15, "Europe/Paris")).await.unwrap();
        let utc_same_day = summary(&client, &scope(15, 15, "UTC")).await.unwrap();

        assert_eq!(paris_next_day.pageviews, 1);
        assert_eq!(paris_same_day.pageviews, 0);
        assert_eq!(utc_same_day.pageviews, 1);
    })
    .await;
}

#[tokio::test]
async fn reinserting_a_batch_does_not_change_the_counts() {
    with_database(|client| async move {
        let events = reference_events();
        insert_events(&client, &events).await.unwrap();
        insert_events(&client, &events).await.unwrap();

        let result = summary(&client, &scope(15, 15, "UTC")).await.unwrap();

        assert_eq!(result.pageviews, 7);
        assert_eq!(result.visits, 4);
    })
    .await;
}

#[tokio::test]
async fn other_sites_are_never_counted() {
    with_database(|client| async move {
        let mut events = reference_events();
        events.extend(rows(vec![pageview(50, 500, "/x", at(15, 9, 0, 0)).site(2)]));
        insert_events(&client, &events).await.unwrap();

        let result = summary(&client, &scope(15, 15, "UTC")).await.unwrap();

        assert_eq!(result.pageviews, 7);
    })
    .await;
}

#[tokio::test]
async fn entry_and_exit_pages_come_from_the_first_and_last_pageview_of_each_visit() {
    with_database(|client| async move {
        insert_events(&client, &reference_events()).await.unwrap();
        let scope = scope(15, 15, "UTC");

        let entries = pages(&client, &scope, PageList::Entry, 10).await.unwrap();
        let exits = pages(&client, &scope, PageList::Exit, 10).await.unwrap();

        let entries: Vec<_> = entries
            .iter()
            .map(|r| (r.value.as_str(), r.visits, r.visitors))
            .collect();
        let exits: Vec<_> = exits.iter().map(|r| (r.value.as_str(), r.visits)).collect();
        assert_eq!(entries, [("/home", 3, 2), ("/pricing", 1, 1)]);
        assert_eq!(exits, [("/blog", 1), ("/contact", 1), ("/home", 1), ("/pricing", 1)]);
    })
    .await;
}

#[tokio::test]
async fn top_pages_rank_by_pageviews() {
    with_database(|client| async move {
        insert_events(&client, &reference_events()).await.unwrap();

        let top = pages(&client, &scope(15, 15, "UTC"), PageList::Top, 2).await.unwrap();

        let top: Vec<_> = top
            .iter()
            .map(|r| (r.value.as_str(), r.pageviews, r.visitors))
            .collect();
        assert_eq!(top, [("/home", 3, 2), ("/pricing", 2, 2)]);
    })
    .await;
}

#[tokio::test]
async fn the_direct_source_filter_matches_visits_without_referrer() {
    with_database(|client| async move {
        insert_events(&client, &reference_events()).await.unwrap();
        let mut direct = scope(15, 15, "UTC");
        direct.filters.source = Some("Direct".into());

        let result = summary(&client, &direct).await.unwrap();

        assert_eq!(result.visits, 1);
        assert_eq!(result.pageviews, 1);
        assert_eq!(result.bounce_rate, 100.0);
    })
    .await;
}

#[tokio::test]
async fn filters_combine_at_event_level() {
    with_database(|client| async move {
        insert_events(&client, &reference_events()).await.unwrap();
        let mut filtered = scope(15, 15, "UTC");
        filtered.filters.country = Some("FR".into());
        filtered.filters.device = Some("desktop".into());
        filtered.filters.page = Some("/home".into());
        filtered.filters.source = Some("google.com".into());

        let result = summary(&client, &filtered).await.unwrap();

        assert_eq!((result.visits, result.pageviews), (1, 1));
    })
    .await;
}

#[tokio::test]
async fn sources_fall_back_on_the_utm_source_then_direct() {
    with_database(|client| async move {
        insert_events(&client, &reference_events()).await.unwrap();
        let shortened_link = pageview(5, 50, "/", at(15, 13, 0, 0)).utm_source("social");
        insert_events(&client, &[shortened_link.row()]).await.unwrap();

        let sources = breakdown(&client, &scope(15, 15, "UTC"), Dimension::Source, 10)
            .await
            .unwrap();

        let sources: Vec<_> = sources.iter().map(|r| (r.value.as_str(), r.visits)).collect();
        assert_eq!(
            sources,
            [("google.com", 2), ("Direct", 1), ("news.com", 1), ("social", 1)]
        );

        let mut direct = scope(15, 15, "UTC");
        direct.filters.source = Some("Direct".into());
        assert_eq!(summary(&client, &direct).await.unwrap().visits, 1);
    })
    .await;
}

#[tokio::test]
async fn browser_versions_are_ranked_and_filterable() {
    with_database(|client| async move {
        let events = rows(vec![
            pageview(1, 10, "/", at(15, 10, 0, 0)).browser("Chrome", "131", "Windows"),
            pageview(2, 20, "/", at(15, 10, 0, 0)).browser("Chrome", "131", "macOS"),
            pageview(3, 30, "/", at(15, 10, 0, 0)).browser("Chrome", "120", "Windows"),
            pageview(4, 40, "/", at(15, 10, 0, 0)).browser("Unknown", "", "Unknown"),
        ]);
        insert_events(&client, &events).await.unwrap();

        let versions = breakdown(&client, &scope(15, 15, "UTC"), Dimension::BrowserVersion, 10)
            .await
            .unwrap();
        let versions: Vec<_> = versions.iter().map(|r| (r.value.as_str(), r.visitors)).collect();
        assert_eq!(versions, [("Chrome 131", 2), ("Chrome 120", 1), ("Unknown", 1)]);

        let mut filtered = scope(15, 15, "UTC");
        filtered.filters.browser_version = Some("Chrome 131".into());
        filtered.filters.os = Some("Windows".into());
        assert_eq!(summary(&client, &filtered).await.unwrap().visits, 1);

        let mut by_browser = scope(15, 15, "UTC");
        by_browser.filters.browser = Some("Chrome".into());
        assert_eq!(summary(&client, &by_browser).await.unwrap().visits, 3);
    })
    .await;
}

#[tokio::test]
async fn visits_are_listed_newest_first_and_described_in_full() {
    with_database(|client| async move {
        insert_events(&client, &reference_events()).await.unwrap();

        let all = visits(&client, &scope(15, 15, "UTC"), true, 10, 0).await.unwrap();
        let starts: Vec<_> = all.iter().map(|v| v.entry_page.as_str()).collect();
        assert_eq!(starts, ["/home", "/pricing", "/home", "/home"]);

        let first = &all[3];
        assert_eq!((first.exit_page.as_str(), first.pageviews), ("/contact", 3));
        assert_eq!(first.source, "google.com");
        assert_eq!(first.browser, "Firefox 121");

        let mut contact = scope(15, 15, "UTC");
        contact.filters.page = Some("/contact".into());
        let filtered = visits(&client, &contact, true, 10, 0).await.unwrap();
        assert_eq!(filtered.len(), 1);
        assert_eq!(filtered[0].pageviews, 3);

        let mut american = scope(15, 15, "UTC");
        american.filters.country = Some("US".into());
        american.filters.browser = Some("Firefox".into());
        american.filters.source = Some("Direct".into());
        assert_eq!(visits(&client, &american, true, 10, 0).await.unwrap().len(), 1);

        let page_two = visits(&client, &scope(15, 15, "UTC"), true, 2, 2).await.unwrap();
        assert_eq!(page_two.len(), 2);

        let lasting = visits(&client, &scope(15, 15, "UTC"), false, 10, 0).await.unwrap();
        let lasting: Vec<_> = lasting.iter().map(|v| v.visit_id.as_u128()).collect();
        assert_eq!(lasting, [4, 3, 1]);
        assert_eq!(instant_visits_count(&client, &scope(15, 15, "UTC")).await.unwrap(), 1);
    })
    .await;
}

#[tokio::test]
async fn only_the_instant_visits_of_the_scope_are_deleted() {
    with_database(|client| async move {
        let mut events = reference_events();
        events.extend(rows(vec![custom(5, 50, "rate_media", at(15, 9, 0, 0))]));
        insert_events(&client, &events).await.unwrap();

        let mut elsewhere = scope(15, 15, "UTC");
        elsewhere.filters.country = Some("ZZ".into());
        assert_eq!(delete_instant_visits(&client, &elsewhere).await.unwrap(), 0);

        assert_eq!(delete_instant_visits(&client, &scope(15, 15, "UTC")).await.unwrap(), 1);
        assert_eq!(instant_visits_count(&client, &scope(15, 15, "UTC")).await.unwrap(), 0);
        let remaining = visits(&client, &scope(15, 15, "UTC"), false, 10, 0).await.unwrap();
        let remaining: Vec<_> = remaining.iter().map(|v| v.visit_id.as_u128()).collect();
        assert_eq!(remaining, [4, 3, 1, 5]);
    })
    .await;
}

#[tokio::test]
async fn a_visit_shows_its_journey_and_the_visitors_other_visits_that_day() {
    with_database(|client| async move {
        insert_events(&client, &reference_events()).await.unwrap();
        let signup_visit = uuid::Uuid::from_u128(3);

        let journey = visit_events(&client, SITE, signup_visit).await.unwrap();
        let steps: Vec<_> = journey.iter().map(|e| (e.kind.as_str(), e.name.as_str())).collect();
        assert_eq!(steps, [("pageview", "pageview"), ("custom", "signup")]);

        let returning = visit(&client, SITE, uuid::Uuid::from_u128(4)).await.unwrap().unwrap();
        let same_day = visitor_visits(&client, SITE, &returning).await.unwrap();
        let ids: Vec<_> = same_day.iter().map(|v| v.visit_id.as_u128()).collect();
        assert_eq!(ids, [1, 4]);

        assert!(visit(&client, SITE + 1, signup_visit).await.unwrap().is_none());
    })
    .await;
}

#[tokio::test]
async fn timeseries_fills_empty_days_and_hours() {
    with_database(|client| async move {
        insert_events(&client, &reference_events()).await.unwrap();

        let days = timeseries(&client, &scope(14, 16, "UTC"), Interval::Day).await.unwrap();
        let hours = timeseries(&client, &scope(15, 15, "UTC"), Interval::Hour)
            .await
            .unwrap();

        let days: Vec<_> = days
            .iter()
            .map(|p| (p.bucket.as_str(), p.visitors, p.visits, p.pageviews))
            .collect();
        assert_eq!(
            days,
            [
                ("2026-01-14", 0, 0, 0),
                ("2026-01-15", 3, 4, 7),
                ("2026-01-16", 0, 0, 0)
            ]
        );
        assert_eq!(hours.len(), 24);
        assert_eq!(hours[10].bucket, "2026-01-15T10:00:00");
        assert_eq!(hours[10].pageviews, 3);
        assert_eq!(hours[13].pageviews, 0);
        assert_eq!(hours[14].pageviews, 2);
    })
    .await;
}

#[tokio::test]
async fn custom_events_and_their_properties_are_aggregated() {
    with_database(|client| async move {
        let events = rows(vec![
            custom(1, 10, "signup", at(15, 10, 0, 0)).prop("plan", "pro"),
            custom(2, 20, "signup", at(15, 11, 0, 0))
                .prop("plan", "pro")
                .prop("source", "ad"),
            custom(2, 20, "signup", at(15, 11, 5, 0)).prop("plan", "free"),
            custom(3, 30, "download", at(15, 12, 0, 0)),
            pageview(3, 30, "/", at(15, 12, 1, 0)),
        ]);
        insert_events(&client, &events).await.unwrap();
        let scope = scope(15, 15, "UTC");

        let names = custom_events(&client, &scope, 10).await.unwrap();
        let properties = event_properties(&client, &scope, "signup", 10).await.unwrap();

        let names: Vec<_> = names
            .iter()
            .map(|e| (e.name.as_str(), e.occurrences, e.visitors))
            .collect();
        assert_eq!(names, [("signup", 3, 2), ("download", 1, 1)]);
        let properties: Vec<_> = properties
            .iter()
            .map(|p| {
                (
                    p.key.as_str(),
                    p.value.as_str(),
                    p.occurrences,
                    p.key_occurrences,
                    p.key_values,
                )
            })
            .collect();
        assert_eq!(
            properties,
            [
                ("plan", "pro", 2, 3, 2),
                ("plan", "free", 1, 3, 2),
                ("source", "ad", 1, 1, 1)
            ]
        );

        let most_frequent = event_properties(&client, &scope, "signup", 1).await.unwrap();
        let most_frequent: Vec<_> = most_frequent
            .iter()
            .map(|p| (p.key.as_str(), p.value.as_str()))
            .collect();
        assert_eq!(most_frequent, [("plan", "pro"), ("source", "ad")]);

        let occurrences = event_occurrences(&client, &scope, "signup", 2).await.unwrap();
        let occurrences: Vec<_> = occurrences
            .iter()
            .map(|o| (o.visit_id.as_u128(), o.props.clone()))
            .collect();
        assert_eq!(
            occurrences,
            [
                (2, vec![("plan".to_owned(), "free".to_owned())]),
                (
                    2,
                    vec![
                        ("plan".to_owned(), "pro".to_owned()),
                        ("source".to_owned(), "ad".to_owned())
                    ]
                ),
            ]
        );
    })
    .await;
}

#[tokio::test]
async fn user_values_are_bound_not_interpolated() {
    with_database(|client| async move {
        insert_events(&client, &reference_events()).await.unwrap();
        let mut hostile = scope(15, 15, "UTC");
        hostile.filters.page = Some("/home' OR 1=1 --".into());

        let result = summary(&client, &hostile).await.unwrap();
        assert_eq!(result.pageviews, 0);

        let bad_zone = scope(15, 15, "UTC'); DROP TABLE events; --");
        assert!(matches!(
            summary(&client, &bad_zone).await,
            Err(Error::InvalidTimezone(_))
        ));
    })
    .await;
}

#[tokio::test]
async fn the_server_reports_its_usage_and_the_events_it_stores() {
    with_database(|client| async move {
        insert_events(&client, &reference_events()).await.unwrap();

        let usage = server_usage(&client).await.unwrap();
        assert_eq!(usage.events, reference_events().len() as u64);
        assert!(usage.memory_bytes > 0);
        assert!(usage.disk_bytes > 0);
    })
    .await;
}
