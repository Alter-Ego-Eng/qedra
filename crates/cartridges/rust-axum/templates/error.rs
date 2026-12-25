//! API errors, as JSON that names the model element involved when there is
//! one.

use axum::Json;
use axum::http::header::WWW_AUTHENTICATE;
use axum::http::{HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use serde_json::json;
use tokio_postgres::error::SqlState;

use crate::model::{Refusal, Violation};

#[derive(Debug)]
pub enum ApiError {
    Unauthorized,
    NotFound,
    /// Rules of the model that the change would break.
    Rules(Vec<Violation>),
    /// An event that cannot happen now.
    Refused(Refusal),
    /// A reference to a missing object, or a deletion of an object that
    /// others still refer to: the name of the database constraint.
    Reference(String),
    /// A concurrent change locked the same objects in another order: the
    /// database undid this one, which may simply be sent again.
    Busy,
    /// It took too long, and nothing was changed.
    Slow,
{{GUESSES}}    Internal(String),
}

impl From<tokio_postgres::Error> for ApiError {
    fn from(e: tokio_postgres::Error) -> Self {
        if e.code() == Some(&SqlState::FOREIGN_KEY_VIOLATION) {
            let constraint = e.as_db_error().and_then(|d| d.constraint());
            return ApiError::Reference(constraint.unwrap_or("a foreign key").to_string());
        }
        if e.code() == Some(&SqlState::T_R_DEADLOCK_DETECTED)
            || e.code() == Some(&SqlState::T_R_SERIALIZATION_FAILURE)
        {
            return ApiError::Busy;
        }
        if e.code() == Some(&SqlState::QUERY_CANCELED) {
            return ApiError::Slow;
        }
        ApiError::Internal(fault(&e))
    }
}

/// What the log says of an error of the database: its code and the names of
/// the schema it is about. Never its message or detail, which may hold the
/// values of a row.
fn fault(e: &tokio_postgres::Error) -> String {
    let Some(db) = e.as_db_error() else {
        return e.to_string();
    };
    let names = [db.table(), db.column(), db.constraint()];
    let names: Vec<&str> = names.into_iter().flatten().collect();
    format!("database error {} {}", db.code().code(), names.join(" "))
}

impl From<deadpool_postgres::PoolError> for ApiError {
    fn from(e: deadpool_postgres::PoolError) -> Self {
        ApiError::Internal(match e {
            deadpool_postgres::PoolError::Backend(e) => fault(&e),
            e => e.to_string(),
        })
    }
}

impl From<Refusal> for ApiError {
    fn from(r: Refusal) -> Self {
        ApiError::Refused(r)
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let (status, body) = match self {
            ApiError::Unauthorized => {
                let body = json!({ "error": "unauthorized", "message": "a valid bearer token is required" });
                let mut response = (StatusCode::UNAUTHORIZED, Json(body)).into_response();
                let challenge = HeaderValue::from_static("Bearer");
                response.headers_mut().insert(WWW_AUTHENTICATE, challenge);
                return response;
            }
            ApiError::NotFound => (
                StatusCode::NOT_FOUND,
                json!({ "error": "not-found", "message": "there is no such object" }),
            ),
            ApiError::Rules(violations) => (
                StatusCode::UNPROCESSABLE_ENTITY,
                json!({
                    "error": "rules",
                    "message": "the change breaks rules of the model",
                    "violations": violations,
                }),
            ),
            ApiError::Refused(refusal) => (
                StatusCode::CONFLICT,
                json!({ "error": "refused", "message": refusal.message, "element": refusal.element }),
            ),
            ApiError::Reference(constraint) => (
                StatusCode::CONFLICT,
                json!({
                    "error": "reference",
                    "message": format!("the change would break the reference {constraint}"),
                }),
            ),
            ApiError::Busy => (
                StatusCode::CONFLICT,
                json!({
                    "error": "busy",
                    "message": "a concurrent change used the same objects: send the request again",
                }),
            ),
{{TOO_MANY}}            ApiError::Slow => (
                StatusCode::SERVICE_UNAVAILABLE,
                json!({
                    "error": "slow",
                    "message": "the request took too long",
                }),
            ),
            ApiError::Internal(error) => {
                tracing::error!(%error, "internal error");
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    json!({ "error": "internal", "message": "internal error" }),
                )
            }
        };
        (status, Json(body)).into_response()
    }
}
