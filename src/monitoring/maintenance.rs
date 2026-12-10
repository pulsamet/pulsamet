//! Fenêtres de maintenance : les contrôles continuent, les alertes attendent la fin de la fenêtre.

use std::collections::HashMap;

use laravel::db;
use laravel::model::update;
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use laravel::time::civil::{Date, DateTime, Time};
use laravel::time::tz::TimeZone;
use pulsamet_monitoring::stats::Interval;

use crate::models::{MaintenanceWindow, Monitor, MonitorIncident};
use crate::monitoring::notifications;

/// Intervalles UTC (millisecondes) pendant lesquels la fenêtre s'applique, entre `from` et `to`.
pub fn intervals(window: &MaintenanceWindow, from: Timestamp, to: Timestamp) -> Vec<Interval> {
    let Ok(tz) = TimeZone::get(&window.timezone) else {
        return Vec::new();
    };

    let found = match window.kind.as_str() {
        "once" => once(window.starts_at, window.ends_at, &tz).into_iter().collect(),
        "weekly" => {
            let (Some(start), Some(end)) = (
                parse_time(window.start_time.as_deref()),
                parse_time(window.end_time.as_deref()),
            ) else {
                return Vec::new();
            };
            weekly(&window.weekdays, start, end, &tz, from, to)
        }
        _ => Vec::new(),
    };

    let range = Interval::new(from.as_millisecond(), to.as_millisecond());
    found
        .into_iter()
        .filter_map(|interval| interval.intersect(range))
        .collect()
}

fn once(starts_at: Option<DateTime>, ends_at: Option<DateTime>, tz: &TimeZone) -> Option<Interval> {
    let start = starts_at?.to_zoned_datetime(tz.clone()).ok()?.timestamp();
    let end = ends_at?.to_zoned_datetime(tz.clone()).ok()?.timestamp();

    Some(Interval::new(start.as_millisecond(), end.as_millisecond()))
}

/// Occurrences hebdomadaires, calculées dans le fuseau de la fenêtre pour suivre les changements
/// d'heure ; une fin antérieure au début désigne le lendemain (fenêtre de nuit).
pub fn weekly(weekdays: &[i8], start: Time, end: Time, tz: &TimeZone, from: Timestamp, to: Timestamp) -> Vec<Interval> {
    let first = from
        .to_zoned_datetime(tz.clone())
        .date()
        .yesterday()
        .unwrap_or(Date::MIN);
    let last = to.to_zoned_datetime(tz.clone()).date();

    std::iter::successors(Some(first), |day| day.tomorrow().ok())
        .take_while(|day| *day <= last)
        .filter(|day| weekdays.contains(&day.weekday().to_monday_one_offset()))
        .filter_map(|day| {
            let end_day = if end <= start { day.tomorrow().ok()? } else { day };
            let start = day.to_datetime(start).to_zoned_datetime(tz.clone()).ok()?.timestamp();
            let end = end_day.to_datetime(end).to_zoned_datetime(tz.clone()).ok()?.timestamp();
            Some(Interval::new(start.as_millisecond(), end.as_millisecond()))
        })
        .collect()
}

pub fn parse_time(value: Option<&str>) -> Option<Time> {
    value?.parse().ok()
}

#[derive(db::FromRow)]
struct Target {
    monitor_id: Uuid,
    maintenance_window_id: i64,
}

/// Fenêtres actives qui ciblent un groupe de moniteurs, chargées en deux requêtes.
pub struct Targets {
    windows: HashMap<i64, MaintenanceWindow>,
    by_monitor: HashMap<Uuid, Vec<i64>>,
}

impl Targets {
    /// Chaque fenêtre une seule fois, même si elle cible plusieurs moniteurs.
    pub fn windows(&self) -> impl Iterator<Item = &MaintenanceWindow> {
        self.windows.values()
    }

    pub fn is_active(&self, monitor_id: Uuid, at: Timestamp) -> bool {
        let Some(ids) = self.by_monitor.get(&monitor_id) else {
            return false;
        };

        covers(ids.iter().filter_map(|id| self.windows.get(id)), at)
    }
}

pub async fn windows_for_monitors(monitor_ids: &[Uuid]) -> laravel::Result<Targets> {
    if monitor_ids.is_empty() {
        return Ok(Targets {
            windows: HashMap::new(),
            by_monitor: HashMap::new(),
        });
    }

    let targets = db::query!(
        "SELECT monitor_id, maintenance_window_id FROM monitor_maintenance_targets WHERE monitor_id IN ({...monitor_ids})"
    )
    .select_as::<Target>()
    .await?;
    let window_ids: Vec<i64> = targets.iter().map(|target| target.maintenance_window_id).collect();
    let windows: HashMap<i64, MaintenanceWindow> = MaintenanceWindow::query()
        .filter(MaintenanceWindow::id.is_in(window_ids) & MaintenanceWindow::active.eq(true))
        .get()
        .await?
        .into_iter()
        .map(|window| (window.id, window))
        .collect();

    let mut by_monitor: HashMap<Uuid, Vec<i64>> = HashMap::new();
    for target in targets {
        if windows.contains_key(&target.maintenance_window_id) {
            by_monitor
                .entry(target.monitor_id)
                .or_default()
                .push(target.maintenance_window_id);
        }
    }

    Ok(Targets { windows, by_monitor })
}

/// Fenêtres actives qui ciblent le moniteur.
pub async fn windows_for(monitor_id: Uuid) -> laravel::Result<Vec<MaintenanceWindow>> {
    let mut windows: Vec<MaintenanceWindow> = windows_for_monitors(&[monitor_id])
        .await?
        .windows
        .into_values()
        .collect();
    windows.sort_by_key(|window| window.id);

    Ok(windows)
}

/// Intervalles de maintenance d'un moniteur sur une période, fusionnés.
pub async fn monitor_intervals(monitor_id: Uuid, from: Timestamp, to: Timestamp) -> laravel::Result<Vec<Interval>> {
    monitors_intervals(&[monitor_id], from, to).await
}

/// Intervalles de maintenance d'un groupe de moniteurs sur une période, fusionnés.
pub async fn monitors_intervals(
    monitor_ids: &[Uuid],
    from: Timestamp,
    to: Timestamp,
) -> laravel::Result<Vec<Interval>> {
    let targets = windows_for_monitors(monitor_ids).await?;
    let all: Vec<Interval> = targets
        .windows()
        .flat_map(|window| intervals(window, from, to))
        .collect();

    Ok(pulsamet_monitoring::stats::union(&all))
}

pub async fn is_active(monitor_id: Uuid, at: Timestamp) -> laravel::Result<bool> {
    Ok(windows_for_monitors(&[monitor_id]).await?.is_active(monitor_id, at))
}

/// `true` si au moins l'un des moniteurs est en maintenance à cet instant.
pub async fn any_active(monitor_ids: &[Uuid], at: Timestamp) -> laravel::Result<bool> {
    Ok(covers(windows_for_monitors(monitor_ids).await?.windows(), at))
}

fn covers<'a>(windows: impl IntoIterator<Item = &'a MaintenanceWindow>, at: Timestamp) -> bool {
    let instant = at.as_millisecond();

    windows
        .into_iter()
        .flat_map(|window| intervals(window, at - 1.seconds(), at + 1.seconds()))
        .any(|interval| interval.start <= instant && instant < interval.end)
}

/// À la fin d'une maintenance, une panne toujours en cours est notifiée une seule fois.
pub async fn release_held_alerts() -> laravel::Result<()> {
    let now = crate::monitoring::now();
    let held = MonitorIncident::query()
        .filter(MonitorIncident::ended_at.is_null() & MonitorIncident::down_notified.eq(false))
        .filter(MonitorIncident::imported.eq(false))
        .get()
        .await?;

    for mut incident in held {
        if is_active(incident.monitor_id, now).await? {
            continue;
        }
        let Some(monitor) = Monitor::find(incident.monitor_id).await? else {
            continue;
        };
        update!(incident { down_notified: true }).await?;
        notifications::incident_down(&monitor, &incident).await?;
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use laravel::time::civil::time;

    use super::*;

    fn at(value: &str) -> Timestamp {
        value.parse().unwrap()
    }

    #[test]
    fn weekly_windows_follow_daylight_saving_changes() {
        let paris = TimeZone::get("Europe/Paris").unwrap();
        // Dimanche 29 mars 2026 : passage à l'heure d'été en France.
        let found = weekly(
            &[6, 7],
            time(1, 0, 0, 0),
            time(4, 0, 0, 0),
            &paris,
            at("2026-03-28T00:00:00Z"),
            at("2026-03-30T00:00:00Z"),
        );

        assert_eq!(
            found,
            [
                Interval::new(
                    at("2026-03-28T00:00:00Z").as_millisecond(),
                    at("2026-03-28T03:00:00Z").as_millisecond()
                ),
                // 1 h à 4 h locales ne durent que deux heures ce jour-là.
                Interval::new(
                    at("2026-03-29T00:00:00Z").as_millisecond(),
                    at("2026-03-29T02:00:00Z").as_millisecond()
                ),
            ]
        );
    }

    #[test]
    fn overnight_windows_end_the_next_day() {
        let found = weekly(
            &[1],
            time(23, 0, 0, 0),
            time(2, 0, 0, 0),
            &TimeZone::UTC,
            at("2026-12-07T00:00:00Z"),
            at("2026-12-08T12:00:00Z"),
        );

        assert_eq!(
            found,
            [Interval::new(
                at("2026-12-07T23:00:00Z").as_millisecond(),
                at("2026-12-08T02:00:00Z").as_millisecond()
            )]
        );
    }
}
