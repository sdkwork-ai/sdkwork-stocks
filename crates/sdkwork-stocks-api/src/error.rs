use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::json;

/// Typed API error. Every variant maps to an RFC 9457 ProblemDetail response.
#[derive(Debug, thiserror::Error)]
pub enum StocksApiError {
    #[error("not found: {0}")]
    NotFound(String),
    #[error("bad request: {0}")]
    BadRequest(String),
    #[error("unauthorized: {0}")]
    Unauthorized(String),
    #[error("storage error: {0}")]
    Storage(#[from] sqlx::Error),
}

impl IntoResponse for StocksApiError {
    fn into_response(self) -> Response {
        let (status, code, title, detail) = match self {
            Self::NotFound(detail) => (StatusCode::NOT_FOUND, 40401, "Not Found", detail),
            Self::BadRequest(detail) => (StatusCode::BAD_REQUEST, 40001, "Bad Request", detail),
            Self::Unauthorized(detail) => (
                StatusCode::UNAUTHORIZED,
                40101,
                "Authentication Required",
                detail,
            ),
            Self::Storage(error) => {
                tracing::error!("stocks storage error: {error}");
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    50001,
                    "Internal Server Error",
                    "market data is temporarily unavailable".to_owned(),
                )
            }
        };
        let body = Json(json!({
            "type": "about:blank",
            "title": title,
            "status": status.as_u16(),
            "detail": detail,
            "instance": "stocks",
            "code": code,
            "traceId": uuid::Uuid::new_v4().to_string(),
        }));
        let mut response = (status, body).into_response();
        response.headers_mut().insert(
            header::CONTENT_TYPE,
            header::HeaderValue::from_static("application/problem+json"),
        );
        response
    }
}
