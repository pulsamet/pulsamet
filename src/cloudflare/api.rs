//! Appels HTTP vers Cloudflare : une adresse fixe, sans redirection ni proxy.
//!
//! Le token ne quitte ce module que dans l'en-tête `Authorization`. Aucune erreur renvoyée ne
//! contient d'en-tête, de corps de requête ou de réponse brute.

use laravel::http::client::{self, PendingRequest};
use laravel::prelude::*;
use pulsamet_cloudflare::{Failure, GRAPHQL_URL, Request, ZONES_URL};
use serde_json::{Value, json};

const TIMEOUT_SECONDS: i64 = 20;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Zone {
    pub id: String,
    pub name: String,
    pub plan: Option<String>,
}

/// Aucune requête n'est une mutation : `query` seul, jamais de saisie dans le texte.
pub async fn graphql(token: &str, request: &Request) -> Result<Value, Failure> {
    let body = json!({ "query": request.query, "variables": request.variables });
    let reply = send(client::post(GRAPHQL_URL).token(token).json(body)).await?;

    Ok(reply)
}

/// Zone portant exactement ce nom, `None` si le token n'en voit aucune.
pub async fn zone_by_name(token: &str, name: &str) -> Result<Option<Zone>, Failure> {
    let reply = send(client::get(ZONES_URL).token(token).query([("name", name)])).await?;

    Ok(reply["result"].as_array().and_then(|zones| zones.iter().find_map(zone)))
}

pub async fn zone_by_id(token: &str, id: &str) -> Result<Option<Zone>, Failure> {
    if !id.bytes().all(|byte| byte.is_ascii_alphanumeric()) {
        return Ok(None);
    }

    match send(client::get(format!("{ZONES_URL}/{id}")).token(token)).await {
        Ok(reply) => Ok(zone(&reply["result"])),
        Err(Failure::Invalid(_)) => Ok(None),
        Err(failure) => Err(failure),
    }
}

fn zone(value: &Value) -> Option<Zone> {
    Some(Zone {
        id: value["id"].as_str()?.to_owned(),
        name: value["name"].as_str()?.to_lowercase(),
        plan: value["plan"]["name"].as_str().map(str::to_owned),
    })
}

async fn send(request: PendingRequest) -> Result<Value, Failure> {
    let request = request
        .accept_json()
        .timeout(TIMEOUT_SECONDS.seconds())
        .configure_transport(|transport| transport.redirect(client::reqwest::redirect::Policy::none()).no_proxy());

    let response = request.send().await.map_err(|_| Failure::Unavailable)?;
    if let Some(failure) = Failure::from_status(response.status().as_u16(), response.header("retry-after")) {
        return Err(failure);
    }

    response.json().map_err(|_| Failure::Unavailable)
}
