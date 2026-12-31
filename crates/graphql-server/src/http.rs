//! `POST /graphql`. Only a single JSON request with a `Bearer` header is
//! accepted, so there is no upload path and no cross-site form post.

use std::sync::Arc;

use async_graphql::Executor;
use axum::{
    body::to_bytes,
    extract::{Request, State},
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
};

use crate::{AuthError, BearerToken, ErrorCode, auth::authenticate, server::AppState};

fn error_response(status: StatusCode, code: ErrorCode, message: &str) -> Response {
    let body = serde_json::json!({
        "errors": [{ "message": message, "extensions": { "code": code.as_str() } }]
    });
    json_response(status, body.to_string().into_bytes())
}

fn json_response(status: StatusCode, body: Vec<u8>) -> Response {
    let content_type = (header::CONTENT_TYPE, "application/json");
    (status, [content_type], body).into_response()
}

fn unauthorized(error: AuthError) -> Response {
    let mut response = error_response(
        StatusCode::UNAUTHORIZED,
        ErrorCode::Unauthenticated,
        &error.to_string(),
    );
    response
        .headers_mut()
        .insert(header::WWW_AUTHENTICATE, HeaderValue::from_static("Bearer"));
    response
}

/// The `Authorization` header, if any. Cookies are never read.
fn bearer(headers: &HeaderMap) -> Option<Result<BearerToken, AuthError>> {
    let mut values = headers.get_all(header::AUTHORIZATION).iter();
    let value = values.next()?;
    if values.next().is_some() {
        return Some(Err(AuthError::Invalid));
    }
    Some(
        value
            .to_str()
            .map_err(|_| AuthError::Invalid)
            .and_then(BearerToken::parse),
    )
}

fn is_json(headers: &HeaderMap) -> bool {
    headers
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.split(';').next())
        .is_some_and(|mime| mime.trim().eq_ignore_ascii_case("application/json"))
}

pub(crate) async fn handle<E: Executor>(
    State(state): State<Arc<AppState<E>>>,
    request: Request,
) -> Response {
    tokio::time::timeout(state.limits.request_timeout, process(&state, request))
        .await
        .unwrap_or_else(|_| {
            error_response(
                StatusCode::OK,
                ErrorCode::Timeout,
                "the request took too long",
            )
        })
}

async fn process<E: Executor>(state: &AppState<E>, request: Request) -> Response {
    let (parts, body) = request.into_parts();

    // Before the body is read, so that strangers cannot make the server buffer it.
    let principal = match authenticate(
        state.authenticator.as_ref(),
        state.allow_anonymous,
        bearer(&parts.headers),
    )
    .await
    {
        Ok(principal) => principal,
        Err(error) => return unauthorized(error),
    };

    let bad_request = |status, message| error_response(status, ErrorCode::BadUserInput, message);

    if !is_json(&parts.headers) {
        return bad_request(
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            "the content type must be application/json",
        );
    }
    let Ok(body) = to_bytes(body, state.limits.max_body_bytes).await else {
        return bad_request(
            StatusCode::PAYLOAD_TOO_LARGE,
            "the request body is too large",
        );
    };
    if body.trim_ascii_start().starts_with(b"[") {
        return bad_request(StatusCode::BAD_REQUEST, "batch requests are not supported");
    }
    let Ok(mut operation) = serde_json::from_slice::<async_graphql::Request>(&body) else {
        return bad_request(
            StatusCode::BAD_REQUEST,
            "the request is not a GraphQL request",
        );
    };
    if let Some(principal) = principal {
        operation = operation.data(principal);
    }

    let mut result = state.executor.execute(operation).await;
    let headers = std::mem::take(&mut result.http_headers);
    let Ok(body) = serde_json::to_vec(&result) else {
        return error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            ErrorCode::Internal,
            "internal server error",
        );
    };
    let mut response = json_response(StatusCode::OK, body);
    response.headers_mut().extend(headers);
    response
}
