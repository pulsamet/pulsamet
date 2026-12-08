use std::time::{Duration, Instant};

use laravel::foundation::{self, Host};
use sysinfo::{MINIMUM_CPU_UPDATE_INTERVAL, Pid, ProcessRefreshKind, ProcessesToUpdate, System};
use tokio::sync::Mutex;

use crate::models::ProcessUsage;

pub const SERVER: &str = "server";
pub const WORKER: &str = "worker";
pub const SCHEDULER: &str = "scheduler";

/// Au-delà, la mesure précédente est trop ancienne pour donner une moyenne utile : on mesure
/// alors le CPU sur une courte fenêtre.
const STALE_AFTER: Duration = Duration::from_secs(5 * 60);
const WINDOW: Duration = Duration::from_millis(500);

struct Probe {
    system: System,
    refreshed_at: Option<Instant>,
}

static PROBE: Mutex<Option<Probe>> = Mutex::const_new(None);

pub async fn record_current_host() -> laravel::Result<()> {
    let process = match foundation::host() {
        Some(Host::Server) => SERVER,
        Some(Host::Worker { .. }) => WORKER,
        _ => return Ok(()),
    };

    record(process).await
}

pub async fn record_scheduler() -> laravel::Result<()> {
    record(SCHEDULER).await
}

async fn record(process: &str) -> laravel::Result<()> {
    if let Some((memory_bytes, cpu_percent)) = measure().await {
        ProcessUsage::record(process, memory_bytes, cpu_percent).await?;
    }

    Ok(())
}

/// La mémoire résidente du processus et son CPU moyen depuis la mesure précédente, en pourcentage
/// d'un cœur.
async fn measure() -> Option<(u64, f32)> {
    let pid = sysinfo::get_current_pid().ok()?;
    let mut probe = PROBE.lock().await;
    if probe.is_none() {
        *probe = Some(Probe {
            system: System::new().ok()?,
            refreshed_at: None,
        });
    }
    let probe = probe.as_mut()?;

    if probe.refreshed_at.is_none_or(|at| at.elapsed() > STALE_AFTER) {
        refresh(&mut probe.system, pid);
        tokio::time::sleep(WINDOW.max(MINIMUM_CPU_UPDATE_INTERVAL)).await;
    }
    refresh(&mut probe.system, pid);
    probe.refreshed_at = Some(Instant::now());

    let process = probe.system.process(pid)?;

    Some((process.memory(), process.cpu_usage()))
}

fn refresh(system: &mut System, pid: Pid) {
    system.refresh_processes_specifics(
        ProcessesToUpdate::Some(&[pid]),
        true,
        ProcessRefreshKind::nothing().with_cpu().with_memory(),
    );
}
