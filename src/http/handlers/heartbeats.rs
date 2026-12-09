use laravel::prelude::*;

use crate::models::Monitor;
use crate::monitoring::{heartbeat, now};

/// Reçoit le signal d'une tâche planifiée ; le jeton secret de l'adresse identifie le moniteur.
pub async fn store(Params(token): Params<String>) -> laravel::Result<&'static str> {
    let Some(monitor) = Monitor::first_where(Monitor::heartbeat_token.eq(token)).await? else {
        laravel::abort!(404);
    };
    heartbeat::receive(&monitor, now()).await?;

    Ok("OK")
}
