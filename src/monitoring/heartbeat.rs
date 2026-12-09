//! Moniteurs « tâche planifiée » : c'est la tâche qui appelle Pulsamet à chaque exécution.
//!
//! Aucune sonde n'est lancée. À chaque échéance, le résultat est déduit du dernier signal reçu et
//! suit ensuite le même chemin que toute vérification (états, incidents, alertes, maintenance).

use laravel::db;
use laravel::time::{Timestamp, ToSpan};
use pulsamet_monitoring::{CheckResult, ErrorCategory, Status};

use crate::models::{Monitor, MonitorType};
use crate::monitoring::notifications::observed_duration;

pub const DEFAULT_GRACE_SECONDS: i32 = 300;

/// Fréquences proposées : celles des sondes n'ont pas de sens pour une sauvegarde nocturne.
pub const INTERVALS: [i32; 8] = [300, 600, 1800, 3600, 21_600, 43_200, 86_400, 604_800];

pub fn new_token() -> String {
    laravel::str::random(40)
}

pub fn url(monitor: &Monitor) -> Option<String> {
    let token = monitor.heartbeat_token.as_deref()?;

    Some(format!(
        "{}/heartbeat/{token}",
        laravel::config().app.url.trim_end_matches('/')
    ))
}

/// Délai maximal entre deux signaux : la période attendue plus le délai de grâce.
fn allowed_silence(interval_seconds: i32, grace_seconds: i32) -> i64 {
    i64::from(interval_seconds) + i64::from(grace_seconds)
}

/// Première vérification d'un moniteur créé, repris ou modifié : une période entière plus la grâce
/// après le départ, pour laisser à la tâche le temps de se signaler avant de la juger absente.
pub fn first_check_at(kind: MonitorType, interval_seconds: i32, grace_seconds: i32, now: Timestamp) -> Timestamp {
    match kind {
        MonitorType::Heartbeat => now + allowed_silence(interval_seconds, grace_seconds).seconds(),
        _ => now,
    }
}

/// Réussi si un signal est arrivé dans le délai autorisé, sinon échec sans nouvelle tentative.
pub fn evaluate(monitor: &Monitor, now: Timestamp) -> CheckResult {
    let silence = allowed_silence(monitor.interval_seconds, monitor.heartbeat_grace_seconds);

    match monitor.last_heartbeat_at {
        Some(at) if at.as_second() > now.as_second() - silence => CheckResult {
            status: Status::Up,
            ..CheckResult::default()
        },
        last => {
            let mut result = CheckResult::failed(ErrorCategory::HeartbeatMissed, "");
            result.detail = last.map(|at| observed_duration(at, now));
            result
        }
    }
}

/// Enregistre un signal. Un moniteur qui n'est pas au vert est réévalué aussitôt, pour que le
/// rétablissement n'attende pas la prochaine échéance. Un moniteur en pause ignore le signal.
pub async fn receive(monitor: &Monitor, now: Timestamp) -> laravel::Result<()> {
    let id = monitor.id;
    db::query!(
        "UPDATE monitors SET last_heartbeat_at = {now},
            next_check_at = CASE WHEN state <> 'up' AND next_check_at > {now} THEN {now} ELSE next_check_at END
        WHERE id = {id} AND enabled"
    )
    .update()
    .await?;

    Ok(())
}
