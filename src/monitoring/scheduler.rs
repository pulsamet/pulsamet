//! Planification durable des vérifications.
//!
//! Chaque échéance devient une ligne de `monitor_jobs`, unique par moniteur, type et échéance :
//! planifier deux fois ne crée pas deux travaux. Un worker réserve les travaux par bail ; un
//! worker arrêté en pleine vérification laisse un bail expiré que le suivant reprend. Les
//! échéances manquées pendant une panne du planificateur ne sont pas rejouées en rafale : elles
//! restent non observées et la couverture des contrôles le montre.

use laravel::db;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use pulsamet_monitoring::{CheckResult, ErrorCategory, Status};

use crate::config::monitoring::Monitoring;
use crate::models::{JobKind, JobStatus, Monitor, MonitorIncident, MonitorJob, MonitorState, MonitorType, User};
use crate::monitoring::state::{self, Effect, Snapshot};
use crate::monitoring::{certificates, heartbeat, maintenance, notifications, probe_options};

/// Délai maximal d'une tentative, imposé à la saisie.
pub const MAX_TIMEOUT_SECONDS: i64 = 60;

/// Vérifications réussies consécutives, toutes lentes ou toutes rapides, qui font changer l'état de lenteur signalé.
pub const SLOW_CHECKS_TO_CHANGE: i32 = 3;

/// Marge ajoutée au délai d'une vérification avant qu'un autre worker puisse la reprendre.
const LEASE_MARGIN_SECONDS: i64 = 30;

/// Crée les travaux périodiques arrivés à échéance et renvoie leur nombre.
pub async fn plan_due(now: Timestamp) -> laravel::Result<usize> {
    let due = Monitor::query()
        .filter(Monitor::enabled.eq(true) & Monitor::next_check_at.le(now))
        .order_by(Monitor::next_check_at)
        .limit(1000)
        .get()
        .await?;

    let mut planned = 0;
    for monitor in due {
        if plan(&monitor, now).await? {
            planned += 1;
        }
    }

    Ok(planned)
}

async fn plan(monitor: &Monitor, now: Timestamp) -> laravel::Result<bool> {
    let Some(due_at) = monitor.next_check_at else {
        return Ok(false);
    };
    let next = next_slot(due_at, monitor.interval_seconds, now);
    let id = monitor.id;

    // Compare-and-set : si un autre planificateur a déjà avancé l'échéance, il a aussi créé le travail.
    let advanced =
        db::query!("UPDATE monitors SET next_check_at = {next} WHERE id = {id} AND next_check_at = {due_at}")
            .update()
            .await?;
    if advanced == 0 || has_active_sequence(monitor.id).await? {
        return Ok(false);
    }

    let job_id = laravel::str::uuid();
    let kind = JobKind::Periodic.as_str();
    let version = monitor.config_version;
    let inserted = db::query!(
        "INSERT INTO monitor_jobs (id, monitor_id, kind, scheduled_at, config_version, attempt, status, created_at, updated_at)
        VALUES ({job_id}, {id}, {kind}, {due_at}, {version}, 1, 'pending', {now}, {now})
        ON CONFLICT (monitor_id, kind, scheduled_at) DO NOTHING"
    )
    .insert()
    .await?;

    Ok(inserted.rows_affected() > 0)
}

/// Première échéance future ; les échéances déjà passées ne sont pas rattrapées.
pub fn next_slot(due_at: Timestamp, interval_seconds: i32, now: Timestamp) -> Timestamp {
    let interval = i64::from(interval_seconds.max(1)).seconds();
    let next = due_at + interval;

    if next > now { next } else { now + interval }
}

/// Une tentative de confirmation en attente ou une vérification en cours : on ne superpose pas
/// une nouvelle séquence, l'échéance reste non observée.
async fn has_active_sequence(monitor_id: Uuid) -> laravel::Result<bool> {
    MonitorJob::query()
        .filter(MonitorJob::monitor_id.eq(monitor_id))
        .filter(MonitorJob::kind.ne(JobKind::Manual))
        .filter(MonitorJob::status.is_in([JobStatus::Pending, JobStatus::Running]))
        .exists()
        .await
}

/// Réserve jusqu'à `limit` travaux dus, y compris ceux dont le bail a expiré.
pub async fn claim(limit: i64, now: Timestamp) -> laravel::Result<Vec<MonitorJob>> {
    let lease_until = now + (MAX_TIMEOUT_SECONDS + LEASE_MARGIN_SECONDS).seconds();
    let ids = db::query!(
        "UPDATE monitor_jobs SET status = 'running', lease_until = {lease_until}, started_at = {now}, updated_at = {now}
        WHERE id IN (
            SELECT id FROM monitor_jobs
            WHERE (status = 'pending' AND scheduled_at <= {now}) OR (status = 'running' AND lease_until < {now})
            ORDER BY scheduled_at
            LIMIT {limit}
            FOR UPDATE SKIP LOCKED
        )
        RETURNING id"
    )
    .update_returning_all_as::<Uuid>()
    .await?;

    if ids.is_empty() {
        return Ok(Vec::new());
    }

    MonitorJob::query()
        .filter(MonitorJob::id.is_in(ids))
        .order_by(MonitorJob::scheduled_at)
        .get()
        .await
}

/// Lance la vérification d'un travail réservé et applique son résultat.
pub async fn run(job: MonitorJob, settings: &Monitoring) -> laravel::Result<()> {
    let Some(monitor) = Monitor::find(job.monitor_id).await? else {
        return Ok(());
    };

    if is_stale(&job, &monitor, crate::monitoring::now()) {
        return skip(&job).await;
    }

    let result = if monitor.kind == MonitorType::Heartbeat {
        heartbeat::evaluate(&monitor, crate::monitoring::now())
    } else {
        match monitor.target() {
            Some(target) => pulsamet_monitoring::check(&target, &probe_options(&monitor, settings)).await,
            None => CheckResult::failed(ErrorCategory::Internal, "Configuration du moniteur incomplète"),
        }
    };

    finish(job.id, result, crate::monitoring::now()).await
}

/// Une vérification périodique trop en retard (worker arrêté longtemps) n'est plus représentative :
/// elle est abandonnée et l'échéance reste non observée.
fn is_stale(job: &MonitorJob, monitor: &Monitor, now: Timestamp) -> bool {
    if job.kind == JobKind::Manual {
        return false;
    }

    let tolerance = i64::from(monitor.interval_seconds.max(60)).seconds();

    job.config_version != monitor.config_version || !monitor.enabled || job.scheduled_at + tolerance < now
}

async fn skip(job: &MonitorJob) -> laravel::Result<()> {
    let id = job.id;
    let now = crate::monitoring::now();
    db::query!(
        "UPDATE monitor_jobs SET status = 'skipped', lease_until = NULL, finished_at = {now}, updated_at = {now}
        WHERE id = {id} AND status = 'running'"
    )
    .update()
    .await?;

    Ok(())
}

/// Enregistre le résultat et fait évoluer l'état, dans une seule transaction.
///
/// Rejouer `finish` pour un travail déjà terminé ne fait rien : un worker qui reprend un bail
/// expiré ne compte pas deux fois le même contrôle.
pub async fn finish(job_id: Uuid, result: CheckResult, now: Timestamp) -> laravel::Result<()> {
    db::transaction(async |_| {
        let Some(job) = MonitorJob::query()
            .filter(MonitorJob::id.eq(job_id))
            .lock_for_update()
            .first()
            .await?
        else {
            return Ok(());
        };
        if job.status != JobStatus::Running {
            return Ok(());
        }

        let in_maintenance = maintenance::is_active(job.monitor_id, now).await?;
        let mut job = job;
        update!(job {
            status: JobStatus::Done,
            result: Some(serde_json::to_value(&result)?),
            in_maintenance,
            finished_at: Some(now),
            lease_until: None::<Timestamp>,
        })
        .await?;

        if job.kind == JobKind::Manual {
            return Ok(());
        }

        let Some(monitor) = Monitor::query()
            .filter(Monitor::id.eq(job.monitor_id))
            .lock_for_update()
            .first()
            .await?
        else {
            return Ok(());
        };
        // Résultat obsolète : la configuration a changé ou le moniteur est en pause.
        if job.config_version != monitor.config_version || !monitor.enabled {
            return Ok(());
        }

        certificates::record(&monitor, &result, now).await?;
        apply(monitor, &job, &result, in_maintenance, now).await
    })
    .await
}

async fn apply(
    mut monitor: Monitor,
    job: &MonitorJob,
    result: &CheckResult,
    in_maintenance: bool,
    now: Timestamp,
) -> laravel::Result<()> {
    let transition = state::decide(
        Snapshot {
            state: monitor.state,
            failure_count: monitor.failure_count,
            max_retries: monitor.max_retries,
        },
        result.status,
    );

    let first_failure_at = match result.status {
        Status::Up => None,
        _ if transition.starts_sequence => Some(job.scheduled_at.min(now)),
        _ => monitor.first_failure_at,
    };
    let latency = result.latency_ms.and_then(|latency| i32::try_from(latency).ok());
    let category = result.error.map(|error| error.as_str().to_owned());

    update!(monitor {
        state: transition.state,
        failure_count: transition.failure_count,
        first_failure_at,
        last_check_at: Some(now),
        last_latency_ms: latency,
        last_error_category: category,
        last_status_code: result.error.and(result.status_code).map(i32::from),
        last_error_detail: result.error.and(result.detail.clone()),
    })
    .await?;

    if result.status_code.is_some() && result.behind_cloudflare != monitor.behind_cloudflare {
        update!(monitor {
            behind_cloudflare: result.behind_cloudflare
        })
        .await?;
    }

    if !in_maintenance {
        track_slowness(&mut monitor, result, now).await?;
    }

    match transition.effect {
        Effect::None => Ok(()),
        Effect::ScheduleRetry { attempt } => schedule_retry(&monitor, attempt, now).await,
        Effect::OpenIncident => open_incident(&monitor, result, in_maintenance, now).await,
        Effect::CloseIncident => close_incident(&monitor, "recovered", Some(result), now).await,
    }
}

/// Une vérification qui confirme l'état déjà signalé remet le compteur à zéro : il ne compte que les
/// vérifications consécutives qui le contredisent (lentes tant que rien n'est signalé, rapides ensuite).
/// Un échec interrompt la série, car la lenteur ne se juge que sur des vérifications réussies.
async fn track_slowness(monitor: &mut Monitor, result: &CheckResult, now: Timestamp) -> laravel::Result<()> {
    let (Some(threshold), Status::Up, Some(latency)) = (monitor.slow_threshold_ms, result.status, result.latency_ms)
    else {
        if monitor.slow_streak != 0 {
            update!(monitor { slow_streak: 0 }).await?;
        }
        return Ok(());
    };

    let slow = i64::from(latency) > i64::from(threshold);
    let contradicts_reported = slow != monitor.slow_reported;
    let streak = if contradicts_reported {
        monitor.slow_streak + 1
    } else {
        0
    };

    if streak < SLOW_CHECKS_TO_CHANGE {
        if streak != monitor.slow_streak {
            update!(monitor { slow_streak: streak }).await?;
        }
        return Ok(());
    }

    update!(monitor {
        slow_streak: 0,
        slow_reported: slow,
    })
    .await?;

    if slow {
        notifications::response_slow(monitor, latency, threshold, now).await
    } else {
        notifications::response_normal(monitor, latency, threshold, now).await
    }
}

async fn schedule_retry(monitor: &Monitor, attempt: i32, now: Timestamp) -> laravel::Result<()> {
    let scheduled_at = now + i64::from(monitor.retry_interval_seconds.max(1)).seconds();
    let (id, version, kind, job_id) = (
        monitor.id,
        monitor.config_version,
        JobKind::Retry.as_str(),
        laravel::str::uuid(),
    );

    db::query!(
        "INSERT INTO monitor_jobs (id, monitor_id, kind, scheduled_at, config_version, attempt, status, created_at, updated_at)
        VALUES ({job_id}, {id}, {kind}, {scheduled_at}, {version}, {attempt}, 'pending', {now}, {now})
        ON CONFLICT (monitor_id, kind, scheduled_at) DO NOTHING"
    )
    .insert()
    .await?;

    Ok(())
}

async fn open_incident(
    monitor: &Monitor,
    result: &CheckResult,
    in_maintenance: bool,
    now: Timestamp,
) -> laravel::Result<()> {
    let category = result.error.unwrap_or(ErrorCategory::Internal);
    let incident = create!(MonitorIncident {
        monitor_id: monitor.id,
        first_failure_at: monitor.first_failure_at.unwrap_or(now),
        confirmed_at: now,
        error_category: category.as_str(),
        status_code: result.status_code.map(i32::from),
        detail: result.detail.clone(),
        attempts: monitor.failure_count,
        // Pendant une maintenance, l'alerte attend la fin de la fenêtre.
        down_notified: !in_maintenance,
        imported: false,
    })
    .await?;

    if !in_maintenance {
        notifications::incident_down(monitor, &incident).await?;
    }

    Ok(())
}

/// Clôture l'incident ouvert, s'il y en a un. Seul un rétablissement est notifié, et seulement si
/// la panne l'avait été.
pub async fn close_incident(
    monitor: &Monitor,
    reason: &str,
    result: Option<&CheckResult>,
    now: Timestamp,
) -> laravel::Result<()> {
    let Some(mut incident) = MonitorIncident::query()
        .filter(MonitorIncident::monitor_id.eq(monitor.id) & MonitorIncident::ended_at.is_null())
        .first()
        .await?
    else {
        return Ok(());
    };

    update!(incident {
        ended_at: Some(now),
        end_reason: Some(reason.to_owned()),
    })
    .await?;

    if let Some(result) = result
        && incident.down_notified
    {
        notifications::incident_up(monitor, &incident, result).await?;
    }

    Ok(())
}

/// Abandonne les travaux en attente d'un moniteur (pause, modification, suppression).
async fn cancel_pending(monitor_id: Uuid) -> laravel::Result<()> {
    let now = crate::monitoring::now();
    db::query!(
        "UPDATE monitor_jobs SET status = 'skipped', finished_at = {now}, updated_at = {now}
        WHERE monitor_id = {monitor_id} AND status = 'pending' AND kind <> 'manual'"
    )
    .update()
    .await?;

    Ok(())
}

/// La pause clôt la période observée avec le motif « paused », sans prétendre que le site est rétabli.
pub async fn pause(monitor: &mut Monitor, until: Option<Timestamp>) -> laravel::Result<()> {
    let now = crate::monitoring::now();
    db::transaction(async |_| {
        close_incident(monitor, "paused", None, now).await?;
        cancel_pending(monitor.id).await?;
        update!(monitor {
            enabled: false,
            state: MonitorState::Paused,
            failure_count: 0,
            first_failure_at: None::<Timestamp>,
            next_check_at: None::<Timestamp>,
            paused_until: until,
            slow_streak: 0,
            slow_reported: false,
        })
        .await?;

        Ok(())
    })
    .await
}

/// Seuls les moniteurs actifs sont mis en pause : un moniteur déjà arrêté garde sa pause.
pub async fn pause_site(site_id: i64, until: Timestamp) -> laravel::Result<usize> {
    let monitors = Monitor::query()
        .filter(Monitor::site_id.eq(site_id) & Monitor::enabled.eq(true))
        .get()
        .await?;
    let paused = monitors.len();

    for mut monitor in monitors {
        pause(&mut monitor, Some(until)).await?;
    }

    Ok(paused)
}

/// Une pause posée à la main, sans limite, n'est jamais levée par la reprise d'un site.
pub async fn resume_site(site_id: i64) -> laravel::Result<usize> {
    let monitors = Monitor::query()
        .filter(Monitor::site_id.eq(site_id) & Monitor::enabled.eq(false) & Monitor::paused_until.is_not_null())
        .get()
        .await?;
    let resumed = monitors.len();

    for mut monitor in monitors {
        resume(&mut monitor).await?;
    }

    Ok(resumed)
}

/// Relance les moniteurs dont la pause à durée limitée est écoulée.
pub async fn resume_expired(now: Timestamp) -> laravel::Result<()> {
    let expired = Monitor::query()
        .filter(Monitor::enabled.eq(false) & Monitor::paused_until.le(now))
        .get()
        .await?;

    for mut monitor in expired {
        resume(&mut monitor).await?;
    }

    Ok(())
}

/// À la reprise, l'état repart de UNKNOWN et une vérification est due aussitôt (après une période
/// complète pour une tâche planifiée, qui n'est pas sondée).
pub async fn resume(monitor: &mut Monitor) -> laravel::Result<()> {
    let next_check_at = heartbeat::first_check_at(
        monitor.kind,
        monitor.interval_seconds,
        monitor.heartbeat_grace_seconds,
        crate::monitoring::now(),
    );
    update!(monitor {
        enabled: true,
        state: MonitorState::Unknown,
        failure_count: 0,
        first_failure_at: None::<Timestamp>,
        next_check_at: Some(next_check_at),
        paused_until: None::<Timestamp>,
    })
    .await?;

    Ok(())
}

/// Une cible ou une cadence modifiée ouvre une nouvelle série : l'incident en cours est clos
/// sans rétablissement et les résultats en vol sont ignorés.
pub async fn restart(monitor: &mut Monitor) -> laravel::Result<()> {
    let now = crate::monitoring::now();
    db::transaction(async |_| {
        close_incident(monitor, "config_changed", None, now).await?;
        cancel_pending(monitor.id).await?;
        let enabled = monitor.enabled;
        let first_check_at = heartbeat::first_check_at(
            monitor.kind,
            monitor.interval_seconds,
            monitor.heartbeat_grace_seconds,
            now,
        );
        update!(monitor {
            config_version: monitor.config_version + 1,
            state: if enabled {
                MonitorState::Unknown
            } else {
                MonitorState::Paused
            },
            failure_count: 0,
            first_failure_at: None::<Timestamp>,
            next_check_at: enabled.then_some(first_check_at),
            slow_streak: 0,
            slow_reported: false,
        })
        .await?;

        Ok(())
    })
    .await
}

/// Planifie un test manuel immédiat ; il n'a aucun effet sur l'état ni sur les statistiques.
pub async fn queue_manual_test(monitor: &Monitor, user: &User) -> laravel::Result<MonitorJob> {
    create!(MonitorJob {
        monitor_id: monitor.id,
        kind: JobKind::Manual,
        scheduled_at: crate::monitoring::now(),
        config_version: monitor.config_version,
        attempt: 1,
        status: JobStatus::Pending,
        in_maintenance: false,
        user_id: Some(user.id),
    })
    .await
}
