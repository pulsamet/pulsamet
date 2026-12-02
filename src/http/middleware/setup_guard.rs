use laravel::http::{Next, middleware};
use laravel::prelude::*;

use crate::models::Installation;

#[middleware]
pub async fn redirect_to_setup(request: Request, next: Next) -> laravel::Result<Response> {
    if is_exempt(request.path()) || Installation::is_initialized().await? {
        return Ok(next.run(request).await);
    }

    Ok(Redirect::to("/setup").into_response())
}

fn is_exempt(path: &str) -> bool {
    let is_asset = path.rsplit('/').next().is_some_and(|segment| segment.contains('.'));

    is_asset || path == "/setup" || path == "/up" || path.starts_with("/api/") || path.starts_with("/build/")
}
