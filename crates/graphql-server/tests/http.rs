//! `POST /graphql`: authentication, accepted requests, limits and error masking.

mod support;

use std::{
    sync::{Arc, Mutex},
    time::Duration,
};

use axum::{
    body::Body,
    http::{Request, StatusCode},
};
use pawells_graphql_server::Limits;
use serde_json::{Value, json};
use support::{builder, post_request, query, router, send};

const HELLO: &str = r#"{"query":"{ hello }"}"#;

fn code(body: &Value) -> &str {
    body["errors"][0]["extensions"]["code"]
        .as_str()
        .unwrap_or_default()
}

fn message(body: &Value) -> &str {
    body["errors"][0]["message"].as_str().unwrap_or_default()
}

fn limited(change: impl FnOnce(&mut Limits)) -> axum::Router {
    let mut limits = Limits::default();
    change(&mut limits);
    builder().limits(limits).build().0
}

#[test]
fn the_default_limits_are_the_documented_ones() {
    let limits = Limits::default();
    assert_eq!(limits.max_depth, 12);
    assert_eq!(limits.max_complexity, 1000);
    assert_eq!(limits.max_directives, 8);
    assert_eq!(limits.max_recursion, 32);
    assert_eq!(limits.max_nesting, 64);
    assert_eq!(limits.max_selections, 10_000);
    assert_eq!(limits.max_arguments, 64);
    assert_eq!(limits.max_input_bytes, 4_194_304);
    assert_eq!(limits.max_variables, 100);
    assert_eq!(limits.max_operations, 10);
    assert_eq!(limits.max_fragments, 128);
    assert_eq!(limits.max_name_length, 256);
    assert_eq!(limits.max_errors, 50);
    assert_eq!(limits.max_error_message_bytes, 1024);
    assert_eq!(limits.max_operation_id_bytes, 128);
    assert_eq!(limits.max_unacknowledged_connections, 128);
    assert_eq!(limits.max_body_bytes, 131_072);
    assert_eq!(limits.max_message_bytes, 131_072);
    assert_eq!(limits.request_timeout, Duration::from_secs(30));
    assert_eq!(limits.max_subscriptions_per_connection, 32);
    assert_eq!(limits.max_connections, 1024);
}

#[tokio::test]
async fn a_missing_or_invalid_token_gets_401() {
    for token in [None, Some("wrong"), Some("stale")] {
        let (status, headers, body) = send(router(), post_request(token, HELLO)).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{token:?}");
        assert_eq!(headers["www-authenticate"], "Bearer");
        assert_eq!(code(&body), "UNAUTHENTICATED");
        assert!(!body.to_string().contains("wrong"));
    }
}

#[tokio::test]
async fn only_one_bearer_authorization_header_counts() {
    let cases: [&[(&str, &str)]; 4] = [
        &[("authorization", "Basic good")],
        &[("authorization", "good")],
        &[
            ("authorization", "Bearer good"),
            ("authorization", "Bearer good"),
        ],
        &[("cookie", "authorization=Bearer good")],
    ];
    for headers in cases {
        let mut request = Request::post("/graphql").header("content-type", "application/json");
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        let request = request.body(Body::from(HELLO)).unwrap();
        let (status, _, _) = send(router(), request).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{headers:?}");
    }
}

#[tokio::test]
async fn anonymous_access_is_explicit_and_still_refuses_bad_tokens() {
    let router = || builder().allow_anonymous(true).build().0;

    let (status, _, body) = send(router(), post_request(None, HELLO)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["data"]["hello"], "world");

    let (status, _, _) = send(router(), post_request(Some("wrong"), HELLO)).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    let guarded = post_request(None, r#"{"query":"{ secret }"}"#);
    let (_, _, body) = send(router(), guarded).await;
    assert_eq!(code(&body), "UNAUTHENTICATED");
}

#[tokio::test]
async fn guards_check_roles() {
    let body = query(router(), "{ admin }").await;
    assert_eq!(code(&body), "FORBIDDEN");

    let request = post_request(Some("admin"), r#"{"query":"{ admin }"}"#);
    let (_, _, body) = send(router(), request).await;
    assert_eq!(body["data"]["admin"], "admin");
}

#[tokio::test]
async fn get_is_not_allowed() {
    let request = Request::get("/graphql?query=%7Bhello%7D")
        .header("authorization", "Bearer good")
        .body(Body::empty())
        .unwrap();
    let (status, _, _) = send(router(), request).await;
    assert_eq!(status, StatusCode::METHOD_NOT_ALLOWED);
}

#[tokio::test]
async fn only_json_is_accepted() {
    for content_type in [
        None,
        Some("text/plain"),
        Some("application/x-www-form-urlencoded"),
        Some("multipart/form-data; boundary=x"),
        Some("application/graphql"),
    ] {
        let mut request = Request::post("/graphql").header("authorization", "Bearer good");
        if let Some(content_type) = content_type {
            request = request.header("content-type", content_type);
        }
        let request = request.body(Body::from(HELLO)).unwrap();
        let (status, _, _) = send(router(), request).await;
        assert_eq!(
            status,
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            "{content_type:?}"
        );
    }
}

#[tokio::test]
async fn batches_and_other_bodies_are_refused() {
    for body in [
        format!("[{HELLO}]"),
        format!(" \n[{HELLO}]"),
        "{".to_owned(),
    ] {
        let (status, _, body) = send(router(), post_request(Some("good"), body)).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(code(&body), "BAD_USER_INPUT");
    }
}

#[tokio::test]
async fn a_body_over_the_limit_is_refused() {
    let router = limited(|limits| limits.max_body_bytes = HELLO.len() - 1);
    let (status, _, _) = send(router, post_request(Some("good"), HELLO)).await;
    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE);
}

#[tokio::test]
async fn depth_is_limited() {
    let router = limited(|limits| limits.max_depth = 3);
    let body = query(router, "{ node { child { child { id } } } }").await;
    assert_eq!(message(&body), "Query is nested too deep.");
}

#[tokio::test]
async fn complexity_is_limited() {
    let router = limited(|limits| limits.max_complexity = 2);
    let body = query(router, "{ a: hello b: hello c: hello }").await;
    assert_eq!(message(&body), "Query is too complex.");
}

#[tokio::test]
async fn directives_are_limited() {
    let router = limited(|limits| limits.max_directives = 1);
    let body = query(router, "{ hello @include(if: true) @skip(if: false) }").await;
    assert!(message(&body).contains("number of directives"), "{body}");
}

#[tokio::test]
async fn recursion_is_limited() {
    let router = limited(|limits| limits.max_recursion = 2);
    let body = query(router, "{ node { child { child { id } } } }").await;
    assert!(message(&body).contains("recursion depth"), "{body}");
}

#[tokio::test]
async fn a_slow_request_times_out() {
    let router = limited(|limits| limits.request_timeout = Duration::from_millis(100));
    let body = query(router, "{ slow(ms: 60000) }").await;
    assert_eq!(code(&body), "TIMEOUT");
}

#[tokio::test]
async fn the_returned_schema_has_the_timeout_and_masking_too() {
    let mut limits = Limits::default();
    limits.request_timeout = Duration::from_millis(100);
    let (_, schema) = builder().limits(limits).build();

    let response = schema.execute("{ slow(ms: 60000) }").await;
    let body = serde_json::to_value(&response).unwrap();
    assert_eq!(code(&body), "TIMEOUT");

    let response = schema.execute("{ fail }").await;
    let body = serde_json::to_value(&response).unwrap();
    assert_eq!(code(&body), "INTERNAL");
}

#[tokio::test]
async fn introspection_and_suggestions_are_off_by_default() {
    let body = query(router(), "{ __schema { queryType { name } } }").await;
    assert!(body["data"]["__schema"].is_null(), "{body}");

    let body = query(router(), "{ helo }").await;
    assert!(!message(&body).contains("Did you mean"), "{body}");
}

#[tokio::test]
async fn introspection_can_be_switched_on() {
    // The shape of the standard introspection query, which nests past the default depth.
    let mut type_ref = "name".to_owned();
    for _ in 0..9 {
        type_ref = format!("name ofType {{ {type_ref} }}");
    }
    let introspection =
        format!("{{ __schema {{ types {{ fields {{ args {{ type {{ {type_ref} }} }} }} }} }} }}");

    let router = builder().introspection(true).build().0;
    let body = query(router, &introspection).await;
    assert!(body["errors"].is_null(), "{body}");
    assert!(body["data"]["__schema"]["types"].is_array());
}

#[tokio::test]
async fn an_uncoded_resolver_error_is_masked_and_reported() {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let hook = seen.clone();
    let router = builder()
        .on_internal_error(move |error| hook.lock().unwrap().push(error.message.clone()))
        .build()
        .0;

    let body = query(router, "{ fail }").await;
    assert_eq!(code(&body), "INTERNAL");
    assert_eq!(message(&body), "internal server error");
    assert_eq!(body["errors"][0]["path"], json!(["fail"]));
    assert!(!body.to_string().contains("hunter2"));
    assert_eq!(*seen.lock().unwrap(), ["database password is hunter2"]);
}

#[tokio::test]
async fn coded_parse_and_validation_errors_are_unchanged() {
    let body = query(router(), "{ coded }").await;
    assert_eq!(code(&body), "BAD_USER_INPUT");
    assert_eq!(message(&body), "bad input");

    for invalid in ["{ hello", "{ missing }"] {
        let body = query(router(), invalid).await;
        assert_ne!(message(&body), "internal server error", "{body}");
        assert!(body["errors"][0]["extensions"].is_null(), "{body}");
    }
}
