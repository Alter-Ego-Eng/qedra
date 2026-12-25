//! What one request may take of the service.

use std::time::Duration;

use axum::extract::Request;
use axum::middleware::Next;
use axum::response::Response;

use crate::error::ApiError;

/// The most bytes of a request's body; a larger one is refused (413).
pub const BODY: usize = 1_048_576;

/// The longest a request may take, the reading of its body included.
/// A statement of the database stops a little before (`STATEMENT` in
/// `src/db.rs`), so that none goes on for a request that is gone.
const TIME: Duration = Duration::from_secs(30);

/// Answer in time, or give up: what is not committed is undone.
pub async fn in_time(request: Request, next: Next) -> Result<Response, ApiError> {
    let answer = tokio::time::timeout(TIME, next.run(request)).await;
    answer.map_err(|_| ApiError::Slow)
}
