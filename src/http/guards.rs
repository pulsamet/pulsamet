use laravel::auth::RequestGuard;
use laravel::container::singleton;
use laravel::prelude::*;

use crate::models::User;

/// Authentifie l'API Monitoring par jeton `Authorization: Bearer pmt_…`.
#[singleton]
pub struct ApiTokens;

impl RequestGuard for ApiTokens {
    type User = User;

    async fn user(&self, request: &mut Request) -> laravel::Result<Option<User>> {
        match request.bearer_token() {
            Some(token) => User::find_by_api_token(token).await,
            None => Ok(None),
        }
    }
}
