mod handle_inertia_requests;
mod setup_guard;

use laravel::http::{Next, middleware};
use laravel::prelude::*;

pub use handle_inertia_requests::HandleInertiaRequests;
pub use setup_guard::redirect_to_setup;

#[middleware]
pub async fn example_middleware(request: Request, next: Next) -> Response {
    next.run(request).await
}
