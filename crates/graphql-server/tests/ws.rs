//! `graphql-transport-ws` over a real socket. Close codes and names come from
//! the shared vectors.

// The handshake error of the client library is large.
#![allow(clippy::result_large_err)]

mod support;

use std::{net::SocketAddr, time::Duration};

use futures_util::{SinkExt, StreamExt};
use pawells_graphql_server::Limits;
use serde_json::{Value, json};
use support::{Builder, builder, serve};
use tokio::{net::TcpStream, time::timeout};
use tokio_tungstenite::{
    MaybeTlsStream, WebSocketStream, connect_async,
    tungstenite::{Error, Message, client::IntoClientRequest, http::HeaderValue},
};

const PATIENCE: Duration = Duration::from_secs(5);

fn vectors() -> Value {
    serde_json::from_str(include_str!("../../../testdata/vectors/protocol.json")).unwrap()
}

fn text(name: &str) -> String {
    vectors()[name].as_str().unwrap().to_owned()
}

fn close_code(name: &str) -> u16 {
    u16::try_from(vectors()["closeCodes"][name].as_u64().unwrap()).unwrap()
}

#[derive(Debug, PartialEq)]
enum Received {
    Message(Value),
    Closed(u16),
    Gone,
}

struct Client(WebSocketStream<MaybeTlsStream<TcpStream>>);

async fn connect(address: SocketAddr, protocols: Option<&str>) -> Result<(Client, String), Error> {
    let path = vectors()["paths"]["ws"].as_str().unwrap().to_owned();
    let mut request = format!("ws://{address}{path}").into_client_request()?;
    if let Some(protocols) = protocols {
        request.headers_mut().insert(
            "sec-websocket-protocol",
            HeaderValue::from_str(protocols).unwrap(),
        );
    }
    let (socket, response) = connect_async(request).await?;
    let selected = response
        .headers()
        .get("sec-websocket-protocol")
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default()
        .to_owned();
    Ok((Client(socket), selected))
}

fn status(result: Result<(Client, String), Error>) -> u16 {
    match result {
        Err(Error::Http(response)) => response.status().as_u16(),
        Err(error) => panic!("unexpected error: {error}"),
        Ok(_) => panic!("the upgrade was accepted"),
    }
}

fn init(token: Option<&str>) -> Value {
    let Some(token) = token else {
        return json!({ "type": "connection_init" });
    };
    let value = format!("{} {token}", text("bearerScheme"));
    json!({ "type": "connection_init", "payload": { text("connectionInitKey"): value } })
}

fn subscribe(id: &str, query: &str) -> Value {
    json!({ "type": "subscribe", "id": id, "payload": { "query": query } })
}

impl Client {
    async fn open(address: SocketAddr) -> Self {
        connect(address, Some(&text("wsSubprotocol")))
            .await
            .unwrap()
            .0
    }

    async fn ready(address: SocketAddr) -> Self {
        let mut client = Self::open(address).await;
        client.send(init(Some("good"))).await;
        assert_eq!(client.message().await["type"], "connection_ack");
        client
    }

    async fn send(&mut self, message: Value) {
        self.0
            .send(Message::text(message.to_string()))
            .await
            .unwrap();
    }

    async fn receive(&mut self) -> Received {
        loop {
            let next = timeout(PATIENCE, self.0.next())
                .await
                .expect("the server said nothing");
            match next {
                Some(Ok(Message::Text(text))) => {
                    return Received::Message(serde_json::from_str(&text).unwrap());
                }
                Some(Ok(Message::Close(Some(frame)))) => {
                    return Received::Closed(frame.code.into());
                }
                Some(Ok(_)) => {}
                Some(Err(_)) | None => return Received::Gone,
            }
        }
    }

    async fn message(&mut self) -> Value {
        match self.receive().await {
            Received::Message(message) => message,
            other => panic!("expected a message, got {other:?}"),
        }
    }

    async fn closed_with(&mut self, name: &str) {
        assert_eq!(self.receive().await, Received::Closed(close_code(name)));
    }
}

async fn server(configure: impl FnOnce(Builder) -> Builder) -> SocketAddr {
    serve(configure(builder()).build().0).await
}

async fn limited(change: impl FnOnce(&mut Limits)) -> SocketAddr {
    let mut limits = Limits::default();
    change(&mut limits);
    server(|builder| builder.limits(limits)).await
}

#[tokio::test]
async fn only_the_one_subprotocol_is_accepted() {
    let address = server(|builder| builder).await;
    for protocols in [None, Some("graphql-ws"), Some("other")] {
        assert_eq!(
            status(connect(address, protocols).await),
            400,
            "{protocols:?}"
        );
    }
    let both = format!("graphql-ws, {}", text("wsSubprotocol"));
    let (_, selected) = connect(address, Some(&both)).await.unwrap();
    assert_eq!(selected, text("wsSubprotocol"));
}

#[tokio::test]
async fn a_subscription_delivers_and_completes() {
    let address = server(|builder| builder).await;
    let mut client = Client::ready(address).await;
    client
        .send(subscribe("a", "subscription { count(upto: 2) }"))
        .await;
    for expected in 1..=2 {
        let message = client.message().await;
        assert_eq!(message["type"], "next");
        assert_eq!(message["id"], "a");
        assert_eq!(message["payload"]["data"]["count"], expected);
    }
    assert_eq!(
        client.message().await,
        json!({ "type": "complete", "id": "a" })
    );
}

#[tokio::test]
async fn a_ping_is_answered() {
    let address = server(|builder| builder).await;
    let mut client = Client::ready(address).await;
    client.send(json!({ "type": "ping" })).await;
    assert_eq!(client.message().await, json!({ "type": "pong" }));
}

#[tokio::test]
async fn bad_tokens_are_rejected() {
    let address = server(|builder| builder).await;
    for token in [None, Some("wrong"), Some("stale")] {
        let mut client = Client::open(address).await;
        client.send(init(token)).await;
        client.closed_with("rejected").await;
    }

    let mut client = Client::open(address).await;
    let key = text("connectionInitKey");
    client
        .send(json!({ "type": "connection_init", "payload": { key: 1 } }))
        .await;
    client.closed_with("rejected").await;
}

#[tokio::test]
async fn anonymous_access_is_explicit_and_guards_still_apply() {
    let address = server(|builder| builder.allow_anonymous(true)).await;

    let mut client = Client::open(address).await;
    client.send(init(Some("wrong"))).await;
    client.closed_with("rejected").await;

    let mut client = Client::open(address).await;
    client.send(init(None)).await;
    assert_eq!(client.message().await["type"], "connection_ack");
    client.send(subscribe("a", "{ secret }")).await;
    let message = client.message().await;
    assert_eq!(
        message["payload"]["errors"][0]["extensions"]["code"],
        "UNAUTHENTICATED"
    );
}

#[tokio::test]
async fn subscribing_before_init_closes() {
    let address = server(|builder| builder).await;
    let mut client = Client::open(address).await;
    client.send(subscribe("a", "subscription { never }")).await;
    client.closed_with("notInitialised").await;
}

#[tokio::test]
async fn a_second_init_closes() {
    let address = server(|builder| builder).await;
    let mut client = Client::ready(address).await;
    client.send(init(Some("good"))).await;
    client.closed_with("tooManyInitRequests").await;
}

#[tokio::test]
async fn pinging_does_not_postpone_the_init_deadline() {
    let address = limited(|limits| limits.init_timeout = Duration::from_millis(300)).await;
    let mut client = Client::open(address).await;
    let started = tokio::time::Instant::now();
    loop {
        assert!(started.elapsed() < PATIENCE, "the deadline never passed");
        // The send fails once the server has closed; the close frame is still read.
        let _ = client
            .0
            .send(Message::text(json!({ "type": "ping" }).to_string()))
            .await;
        match client.receive().await {
            Received::Message(message) => assert_eq!(message["type"], "pong"),
            other => {
                assert_eq!(other, Received::Closed(close_code("initTimeout")));
                break;
            }
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

#[tokio::test]
async fn a_silent_connection_times_out() {
    let address = limited(|limits| limits.idle_timeout = Duration::from_millis(300)).await;
    let mut client = Client::ready(address).await;
    client.closed_with("idleTimeout").await;
}

#[tokio::test]
async fn a_duplicate_id_closes() {
    let address = server(|builder| builder).await;
    let mut client = Client::ready(address).await;
    client.send(subscribe("a", "subscription { never }")).await;
    client.send(subscribe("a", "subscription { never }")).await;
    client.closed_with("duplicateId").await;
}

#[tokio::test]
async fn subscriptions_are_limited_and_slots_are_freed() {
    let address = limited(|limits| limits.max_subscriptions_per_connection = 1).await;
    let mut client = Client::ready(address).await;

    client.send(subscribe("a", "subscription { never }")).await;
    client.send(subscribe("b", "subscription { never }")).await;
    let refused = client.message().await;
    assert_eq!(refused["type"], "error");
    assert_eq!(refused["id"], "b");
    assert_eq!(
        refused["payload"][0]["extensions"]["code"],
        "TOO_MANY_SUBSCRIPTIONS"
    );

    // Completed by the client, then by the server.
    client.send(json!({ "type": "complete", "id": "a" })).await;
    for _ in 0..2 {
        client
            .send(subscribe("a", "subscription { count(upto: 1) }"))
            .await;
        assert_eq!(client.message().await["type"], "next");
        assert_eq!(client.message().await["type"], "complete");
    }
}

#[tokio::test]
async fn connections_are_limited() {
    let address = limited(|limits| limits.max_connections = 1).await;
    let first = Client::ready(address).await;
    let protocol = text("wsSubprotocol");
    assert_eq!(status(connect(address, Some(&protocol)).await), 503);

    drop(first);
    timeout(PATIENCE, async {
        while connect(address, Some(&protocol)).await.is_err() {
            tokio::task::yield_now().await;
        }
    })
    .await
    .expect("the slot was not freed");
}

#[tokio::test]
async fn an_expired_token_closes_the_connection() {
    let address = server(|builder| builder).await;
    let mut client = Client::open(address).await;
    client.send(init(Some("short"))).await;
    assert_eq!(client.message().await["type"], "connection_ack");
    client.send(subscribe("a", "subscription { never }")).await;
    client.closed_with("tokenExpired").await;
}

#[tokio::test]
async fn limits_apply_to_subscriptions() {
    let address = limited(|limits| limits.max_complexity = 0).await;
    let mut client = Client::ready(address).await;
    client.send(subscribe("a", "subscription { never }")).await;
    let message = client.message().await;
    assert_eq!(
        message["payload"]["errors"][0]["message"],
        "Query is too complex."
    );
    assert_eq!(client.message().await["type"], "complete");
}

#[tokio::test]
async fn a_slow_subscription_item_times_out() {
    let address = limited(|limits| limits.request_timeout = Duration::from_millis(100)).await;
    let mut client = Client::ready(address).await;
    client
        .send(subscribe("a", "subscription { nodes { slow(ms: 60000) } }"))
        .await;
    let message = client.message().await;
    assert_eq!(
        message["payload"]["errors"][0]["extensions"]["code"], "TIMEOUT",
        "{message}"
    );
    assert_eq!(client.message().await["type"], "complete");
}

/// Input is only read as fast as the operations are taken over, which must not
/// stall a client that starts and cancels many of them.
#[tokio::test]
async fn many_cancelled_subscriptions_do_not_stall_the_connection() {
    let address = server(|builder| builder).await;
    let mut client = Client::ready(address).await;
    for id in 0..500 {
        let id = id.to_string();
        client.send(subscribe(&id, "subscription { never }")).await;
        client.send(json!({ "type": "complete", "id": id })).await;
    }
    client.send(subscribe("last", "{ hello }")).await;
    let message = client.message().await;
    assert_eq!(message["id"], "last");
    assert_eq!(message["payload"]["data"]["hello"], "world");
}

#[tokio::test]
async fn an_oversized_message_ends_the_connection() {
    let address = limited(|limits| limits.max_message_bytes = 256).await;
    let mut client = Client::ready(address).await;
    let query = format!("{{ hello }} # {}", "x".repeat(512));
    let _ = client
        .0
        .send(Message::text(subscribe("a", &query).to_string()))
        .await;
    let received = client.receive().await;
    assert!(
        matches!(received, Received::Closed(1009) | Received::Gone),
        "{received:?}"
    );
}

#[tokio::test]
async fn an_invalid_message_closes() {
    let address = server(|builder| builder).await;
    for invalid in ["{", r#"{"type":"unknown"}"#] {
        let mut client = Client::ready(address).await;
        client.0.send(Message::text(invalid)).await.unwrap();
        client.closed_with("rejected").await;
    }
}

#[tokio::test]
async fn errors_are_masked() {
    let address = server(|builder| builder).await;
    let mut client = Client::ready(address).await;
    for query in [
        "subscription { broken }",
        "subscription { failingItem }",
        "{ fail }",
    ] {
        client.send(subscribe("a", query)).await;
        let message = client.message().await;
        assert_eq!(
            message["payload"]["errors"][0]["extensions"]["code"], "INTERNAL",
            "{query}: {message}"
        );
        let text = message.to_string();
        assert!(
            !text.contains("secret") && !text.contains("hunter2"),
            "{text}"
        );
        assert_eq!(client.message().await["type"], "complete");
    }
}

#[tokio::test]
async fn limits_apply_to_operations() {
    let address = limited(|limits| {
        limits.max_depth = 2;
        limits.request_timeout = Duration::from_millis(100);
    })
    .await;
    let mut client = Client::ready(address).await;

    client
        .send(subscribe("a", "{ node { child { id } } }"))
        .await;
    let message = client.message().await;
    assert_eq!(
        message["payload"]["errors"][0]["message"],
        "Query is nested too deep."
    );
    assert_eq!(client.message().await["type"], "complete");

    client.send(subscribe("b", "{ slow(ms: 60000) }")).await;
    let message = client.message().await;
    assert_eq!(
        message["payload"]["errors"][0]["extensions"]["code"],
        "TIMEOUT"
    );
}
