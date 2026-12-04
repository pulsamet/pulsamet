use laravel::http::{Next, Request, Response, middleware};

/// Les fichiers de `/build/assets` portent un hash de leur contenu : une nouvelle version change leur
/// nom, donc le navigateur et le CDN peuvent les garder un an sans jamais les redemander.
#[middleware]
pub async fn cache_built_assets(request: Request, next: Next) -> Response {
    let immutable = request.path().starts_with("/build/assets/");
    let response = next.run(request).await;

    if immutable && response.status().is_success() {
        return response.with_header("cache-control", "public, max-age=31536000, immutable");
    }

    response
}
