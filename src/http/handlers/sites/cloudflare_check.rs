use laravel::prelude::*;

use crate::cloudflare::connection;
use crate::http::handlers::sites::cloudflare_connection::ConnectionInput;
use crate::models::Site;

/// Clé de session du rapport de test, lu par la page des paramètres.
pub const REPORT: &str = "cloudflareCheck";

/// Teste le token et la zone sans rien enregistrer.
pub async fn store(site: Site, Valid(input): Valid<ConnectionInput>) -> laravel::Result<Redirect> {
    let excluded = input.excluded_hosts();
    let report = connection::check(&site, &input.candidate(&excluded))
        .await
        .map_err(connection::CheckError::into_error)?;

    Ok(Redirect::back().with(REPORT, serde_json::to_value(&report)?))
}
