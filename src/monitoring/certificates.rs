//! État du certificat TLS des moniteurs HTTPS, relevé à chaque contrôle.

use laravel::db::Json;
use laravel::model::{create, update};
use laravel::time::Timestamp;
use pulsamet_monitoring::{CheckResult, ErrorCategory};

use crate::models::{Monitor, MonitorTlsState};
use crate::monitoring::notifications;

/// Sous les 30 jours, un certificat de 90 jours est encore en cours de renouvellement automatique :
/// alerter plus tôt signalerait chaque renouvellement normal.
const EXPIRING_DAYS: i64 = 21;
pub const THRESHOLDS: [i64; 4] = [EXPIRING_DAYS, 14, 7, 1];
const DAY_SECONDS: i64 = 86_400;

pub async fn record(monitor: &Monitor, result: &CheckResult, now: Timestamp) -> laravel::Result<()> {
    if !monitor.is_https() {
        return Ok(());
    }

    let invalid = result.error == Some(ErrorCategory::Tls);
    let Some(expires_at) = result
        .tls_not_after
        .and_then(|seconds| Timestamp::from_second(seconds).ok())
    else {
        if invalid {
            save(monitor, None, "invalid", Vec::new(), now).await?;
        }
        return Ok(());
    };

    let days_left = (expires_at.as_second() - now.as_second()).div_euclid(DAY_SECONDS);
    let existing = MonitorTlsState::first_where(MonitorTlsState::monitor_id.eq(monitor.id)).await?;
    // Un certificat renouvelé repart sans seuil déjà notifié.
    let mut notified = match &existing {
        Some(state) if state.expires_at == Some(expires_at) => state.notified_thresholds.to_vec(),
        _ => Vec::new(),
    };

    let crossed: Vec<i64> = THRESHOLDS
        .into_iter()
        .filter(|threshold| days_left <= *threshold && !notified.contains(threshold))
        .collect();
    // Une seule alerte même si plusieurs seuils sont franchis d'un coup : la plus urgente.
    if let Some(threshold) = crossed.iter().min() {
        notifications::certificate_expiring(monitor, expires_at, days_left, *threshold).await?;
        notified.extend(crossed);
    }

    save(monitor, Some(expires_at), state_for(days_left), notified, now).await
}

fn state_for(days_left: i64) -> &'static str {
    match days_left {
        ..0 => "expired",
        0..=EXPIRING_DAYS => "expiring",
        _ => "valid",
    }
}

async fn save(
    monitor: &Monitor,
    expires_at: Option<Timestamp>,
    state: &str,
    notified: Vec<i64>,
    now: Timestamp,
) -> laravel::Result<()> {
    let notified = Json(notified);
    match MonitorTlsState::first_where(MonitorTlsState::monitor_id.eq(monitor.id)).await? {
        Some(mut existing) => {
            update!(existing {
                checked_at: now,
                expires_at: expires_at.or(existing.expires_at),
                state: state,
                notified_thresholds: notified,
            })
            .await?;
        }
        None => {
            create!(MonitorTlsState {
                monitor_id: monitor.id,
                checked_at: now,
                expires_at,
                state,
                notified_thresholds: notified,
            })
            .await?;
        }
    }

    Ok(())
}
