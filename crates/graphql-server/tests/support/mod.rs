//! A schema and helpers shared by the transport tests.

#![allow(dead_code)]

use std::{
    net::SocketAddr,
    time::{Duration, SystemTime},
};

use async_graphql::{
    EmptyMutation, Error, Object, Schema, SchemaBuilder, Subscription,
    futures_util::{Stream, stream},
};
use axum::{
    Router,
    body::Body,
    http::{HeaderMap, Request, StatusCode},
};
use http_body_util::BodyExt;
use pawells_graphql_server::{
    AuthError, Authenticator, BearerToken, ErrorCode, GraphqlServer, GraphqlServerBuilder,
    Principal, RequireAuth, RequireRole, coded_error,
};
use serde_json::Value;
use tower::ServiceExt;

pub struct TestAuthenticator;

impl Authenticator for TestAuthenticator {
    async fn authenticate(&self, token: &BearerToken) -> Result<Principal, AuthError> {
        let now = SystemTime::now();
        match token.expose() {
            "good" => Ok(Principal::new("alice")),
            "admin" => Ok(Principal::new("root").with_role("admin")),
            "short" => Ok(Principal::new("alice").with_expiry(now + Duration::from_millis(500))),
            "stale" => Ok(Principal::new("alice").with_expiry(now - Duration::from_secs(1))),
            _ => Err(AuthError::Invalid),
        }
    }
}

pub struct Node;

#[Object]
impl Node {
    async fn id(&self) -> i32 {
        1
    }

    async fn slow(&self, ms: u64) -> i32 {
        tokio::time::sleep(Duration::from_millis(ms)).await;
        1
    }

    async fn child(&self) -> Node {
        Node
    }
}

pub struct Query;

#[Object]
impl Query {
    async fn hello(&self) -> &str {
        "world"
    }

    async fn sum(&self, values: Vec<i64>) -> i64 {
        values.iter().sum()
    }

    async fn echo(&self, value: String) -> String {
        value
    }

    #[graphql(complexity = "usize::try_from(first).unwrap_or(0) * child_complexity")]
    async fn items(&self, first: i32) -> Vec<Node> {
        (0..first.clamp(0, 10)).map(|_| Node).collect()
    }

    async fn node(&self) -> Node {
        Node
    }

    #[graphql(guard = "RequireAuth")]
    async fn secret(&self) -> &str {
        "secret"
    }

    #[graphql(guard = "RequireRole::new(\"admin\")")]
    async fn admin(&self) -> &str {
        "admin"
    }

    async fn fail(&self) -> Result<Option<i32>, Error> {
        Err(Error::new("database password is hunter2"))
    }

    async fn coded(&self) -> Result<Option<i32>, Error> {
        Err(coded_error(ErrorCode::BadUserInput, "bad input"))
    }

    async fn slow(&self, ms: u64) -> i32 {
        tokio::time::sleep(Duration::from_millis(ms)).await;
        1
    }
}

pub struct SubscriptionRoot;

#[Subscription]
impl SubscriptionRoot {
    async fn count(&self, upto: i32) -> impl Stream<Item = i32> {
        stream::iter(1..=upto)
    }

    async fn nodes(&self) -> impl Stream<Item = Node> {
        stream::iter([Node])
    }

    async fn never(&self) -> impl Stream<Item = i32> {
        stream::pending()
    }

    async fn broken(&self) -> Result<stream::Empty<i32>, Error> {
        Err(Error::new("secret detail"))
    }

    async fn failing_item(&self) -> impl Stream<Item = Result<i32, Error>> {
        stream::iter([Err(Error::new("secret item"))])
    }
}

pub type Builder = GraphqlServerBuilder<Query, EmptyMutation, SubscriptionRoot>;
pub type TestSchema = Schema<Query, EmptyMutation, SubscriptionRoot>;

pub fn schema_builder() -> SchemaBuilder<Query, EmptyMutation, SubscriptionRoot> {
    Schema::build(Query, EmptyMutation, SubscriptionRoot)
}

pub fn builder() -> Builder {
    GraphqlServer::builder(schema_builder(), TestAuthenticator)
}

pub fn router() -> Router {
    builder().build().0
}

/// A `POST /graphql` with a JSON content type and, if given, a bearer token.
pub fn post_request(token: Option<&str>, body: impl Into<Body>) -> Request<Body> {
    let mut request = Request::post("/graphql").header("content-type", "application/json");
    if let Some(token) = token {
        request = request.header("authorization", format!("Bearer {token}"));
    }
    request.body(body.into()).unwrap()
}

pub async fn send(router: Router, request: Request<Body>) -> (StatusCode, HeaderMap, Value) {
    let response = router.oneshot(request).await.unwrap();
    let status = response.status();
    let headers = response.headers().clone();
    let body = response.into_body().collect().await.unwrap().to_bytes();
    let body = serde_json::from_slice(&body).unwrap_or(Value::Null);
    (status, headers, body)
}

/// Runs a query with the token `good`.
pub async fn query(router: Router, query: &str) -> Value {
    let body = serde_json::json!({ "query": query }).to_string();
    let (status, _, body) = send(router, post_request(Some("good"), body)).await;
    assert_eq!(status, StatusCode::OK);
    body
}

/// The server on a real loopback socket, for the life of the test.
pub async fn serve(router: Router) -> SocketAddr {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    address
}
