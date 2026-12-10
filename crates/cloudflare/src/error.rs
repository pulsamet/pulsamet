//! Classement des échecs d'un appel à Cloudflare, sans rien du corps ni des en-têtes de la requête.

use serde_json::Value;

/// Attente par défaut quand Cloudflare limite les appels sans dire pour combien de temps.
pub const DEFAULT_RETRY_AFTER_SECONDS: u64 = 300;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failure {
    /// Token refusé : `401` ou `403`. La synchronisation s'arrête.
    Unauthorized,
    /// Le dataset n'est pas accessible avec ce forfait ou ces permissions.
    NoAccess,
    RateLimited {
        retry_after_seconds: u64,
    },
    /// `5xx`, délai dépassé, réponse illisible : on réessaie plus tard.
    Unavailable,
    /// Autre erreur de la requête, message expurgé.
    Invalid(String),
}

impl Failure {
    /// Échec d'une réponse HTTP, `None` si elle est utilisable.
    pub fn from_status(status: u16, retry_after: Option<&str>) -> Option<Self> {
        match status {
            200..=299 => None,
            401 | 403 => Some(Self::Unauthorized),
            429 => Some(Self::RateLimited {
                retry_after_seconds: retry_after
                    .and_then(|value| value.trim().parse().ok())
                    .unwrap_or(DEFAULT_RETRY_AFTER_SECONDS),
            }),
            500..=599 => Some(Self::Unavailable),
            _ => Some(Self::Invalid(format!("Cloudflare a répondu HTTP {status}"))),
        }
    }

    /// Message affichable : jamais d'en-tête, de corps de requête ni de token.
    pub fn message(&self) -> String {
        match self {
            Self::Unauthorized => "Cloudflare refuse le token (révoqué, expiré ou sans permission).".to_owned(),
            Self::NoAccess => "Ce jeu de données n'est pas accessible avec cette zone ou ce forfait.".to_owned(),
            Self::RateLimited { .. } => "Cloudflare limite temporairement les appels.".to_owned(),
            Self::Unavailable => "Cloudflare est momentanément indisponible.".to_owned(),
            Self::Invalid(message) => message.clone(),
        }
    }
}

/// Classe une erreur GraphQL (renvoyée avec un statut `200`) d'après son message.
pub fn classify_graphql_error(error: &Value) -> Failure {
    let message = error["message"].as_str().unwrap_or_default();
    let lower = message.to_lowercase();

    if lower.contains("does not have access to the path") {
        Failure::NoAccess
    } else if lower.contains("authenticat") || lower.contains("invalid api token") {
        Failure::Unauthorized
    } else if lower.contains("rate limit") {
        Failure::RateLimited {
            retry_after_seconds: DEFAULT_RETRY_AFTER_SECONDS,
        }
    } else {
        Failure::Invalid(sanitize(message))
    }
}

/// Tronque et masque tout ce qui ressemble à un secret avant de stocker ou d'afficher un message.
pub fn sanitize(message: &str) -> String {
    let masked: Vec<String> = message
        .split_whitespace()
        .map(|word| {
            let bare = word.trim_matches(|c: char| !c.is_ascii_alphanumeric());
            if bare.len() >= 32
                && bare
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
            {
                "[masqué]".to_owned()
            } else {
                word.to_owned()
            }
        })
        .collect();

    masked.join(" ").chars().take(200).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn statuses_are_classified() {
        assert_eq!(Failure::from_status(200, None), None);
        assert_eq!(Failure::from_status(401, None), Some(Failure::Unauthorized));
        assert_eq!(Failure::from_status(403, None), Some(Failure::Unauthorized));
        assert_eq!(Failure::from_status(502, None), Some(Failure::Unavailable));
        assert_eq!(
            Failure::from_status(429, Some("120")),
            Some(Failure::RateLimited {
                retry_after_seconds: 120
            })
        );
        assert_eq!(
            Failure::from_status(429, Some("demain")),
            Some(Failure::RateLimited {
                retry_after_seconds: DEFAULT_RETRY_AFTER_SECONDS
            })
        );
    }

    #[test]
    fn graphql_errors_are_classified_by_message() {
        let no_access = json!({ "message": "zone 'abc' does not have access to the path" });
        let auth = json!({ "message": "unable to authenticate request" });

        assert_eq!(classify_graphql_error(&no_access), Failure::NoAccess);
        assert_eq!(classify_graphql_error(&auth), Failure::Unauthorized);
    }

    #[test]
    fn long_secret_looking_words_are_masked() {
        let token = "a".repeat(40);

        assert_eq!(sanitize(&format!("Bearer {token} refusé")), "Bearer [masqué] refusé");
    }
}
