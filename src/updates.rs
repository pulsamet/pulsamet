use laravel::cache;
use laravel::http::client;
use laravel::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::config::pulsamet::Pulsamet;

const LATEST_RELEASE_URL: &str = "https://api.github.com/repos/pulsamet/pulsamet/releases/latest";
const CACHE_KEY: &str = "updates:latest-release";
const CACHE_DAYS: i64 = 7;
const CURRENT: &str = env!("CARGO_PKG_VERSION");

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Release {
    pub version: String,
    pub url: String,
    pub published_at: Option<String>,
    pub notes: String,
}

#[derive(Deserialize)]
struct GithubRelease {
    tag_name: String,
    html_url: String,
    published_at: Option<String>,
    body: Option<String>,
}

/// La dernière release connue reste en cache plusieurs jours : quelques vérifications ratées
/// ne font pas disparaître l'annonce.
pub async fn check() -> laravel::Result<()> {
    if !laravel::config().section::<Pulsamet>().update_check {
        return Ok(());
    }

    let response = client::get(LATEST_RELEASE_URL)
        .header("user-agent", concat!("Pulsamet/", env!("CARGO_PKG_VERSION")))
        .accept("application/vnd.github+json")
        .timeout(10.seconds())
        .await?;

    // GitHub répond 404 tant que le dépôt n'a aucune release publiée...
    if response.status() == 404 {
        return Ok(());
    }

    let latest: GithubRelease = response.ensure_successful()?.json()?;
    let release = Release {
        version: latest.tag_name.trim_start_matches('v').to_owned(),
        url: latest.html_url,
        published_at: latest.published_at,
        notes: latest.body.unwrap_or_default(),
    };

    cache::put(CACHE_KEY, release, CACHE_DAYS.days()).await?;

    Ok(())
}

/// La release à installer, si elle est plus récente que la version qui tourne.
pub async fn available() -> laravel::Result<Option<Release>> {
    if !laravel::config().section::<Pulsamet>().update_check {
        return Ok(None);
    }

    let release = cache::get::<Value>(CACHE_KEY)
        .await?
        .and_then(|cached| serde_json::from_value::<Release>(cached).ok());

    Ok(release.filter(|release| is_newer(&release.version, CURRENT)))
}

fn is_newer(candidate: &str, current: &str) -> bool {
    match (numbers(candidate), numbers(current)) {
        (Some(candidate), Some(current)) => candidate > current,
        _ => false,
    }
}

fn numbers(version: &str) -> Option<(u64, u64, u64)> {
    let mut parts = version.split('.').map(|part| part.parse::<u64>().ok());
    let version = (parts.next()??, parts.next()??, parts.next()??);

    parts.next().is_none().then_some(version)
}

#[cfg(test)]
mod tests {
    use super::is_newer;

    #[test]
    fn versions_compare_by_number_not_by_text() {
        assert!(is_newer("0.10.0", "0.9.9"));
        assert!(is_newer("1.0.0", "0.99.99"));
        assert!(!is_newer("0.2.1", "0.2.1"));
        assert!(!is_newer("0.2.0", "0.2.1"));
        assert!(!is_newer("0.3.0-beta.1", "0.2.1"));
    }
}
