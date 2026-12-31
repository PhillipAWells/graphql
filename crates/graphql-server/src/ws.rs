//! `graphql-transport-ws` on `/graphql/ws`.
//!
//! `async-graphql` runs the operations. It has no subscription limit, silently
//! replaces a duplicate ID and lets a client ping forever without initialising,
//! so every message passes through [`Session`] first. The library only ever sees
//! `connection_init`, `subscribe` and `complete`, with IDs chosen here.

use std::{
    collections::HashMap,
    future::poll_fn,
    pin::pin,
    sync::{Arc, OnceLock},
    time::{Duration, SystemTime},
};

use async_graphql::{Data, Executor};
use async_graphql_axum::{GraphQLProtocol, GraphQLWebSocket};
use axum::{
    extract::{
        FromRequestParts, State, WebSocketUpgrade,
        ws::{CloseFrame, Message, WebSocket},
    },
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
};
use futures_channel::mpsc;
use futures_util::{SinkExt, Stream, StreamExt, stream::SplitSink};
use serde::{Deserialize, Serialize};
use serde_json::value::RawValue;
use tokio::{
    sync::oneshot,
    time::{Instant, sleep_until, timeout},
};

use crate::{
    AuthError, BearerToken, ErrorCode,
    auth::authenticate,
    config::{CONNECTION_INIT_KEY, WS_SUBPROTOCOL, close_code},
    error::shorten,
    server::AppState,
    sockets::Ticket,
};

/// How long to wait for the client to answer a close frame.
const CLOSE_DRAIN: Duration = Duration::from_secs(1);

/// The same for an evicted socket, which no longer counts against any limit.
const EVICTED_DRAIN: Duration = Duration::from_millis(100);

/// The longest reason that fits into a close frame.
const MAX_CLOSE_REASON: usize = 123;

const EVICTED: (u16, &str) = (
    close_code::INIT_TIMEOUT,
    "too many connections are being set up",
);

#[derive(Serialize, Deserialize)]
struct Envelope {
    #[serde(rename = "type")]
    kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    payload: Option<Box<RawValue>>,
}

impl Envelope {
    fn encode(&self) -> String {
        // Strings and already valid JSON: serialising cannot fail.
        serde_json::to_string(self).unwrap_or_default()
    }
}

/// What to do with a message from the client.
enum Action {
    Forward(String),
    Reply(String),
    Close(u16, &'static str),
    Ignore,
}

#[derive(Default)]
struct Session {
    init_received: bool,
    acknowledged: bool,
    max_operations: usize,
    max_id_bytes: usize,
    last_id: u64,
    /// Running operations: the client's ID to ours.
    by_client: HashMap<String, String>,
    /// The same, reversed.
    by_library: HashMap<String, String>,
}

impl Session {
    fn incoming(&mut self, data: &[u8]) -> Action {
        let invalid = Action::Close(close_code::REJECTED, "invalid message");
        let Ok(mut message) = serde_json::from_slice::<Envelope>(data) else {
            return invalid;
        };
        match message.kind.as_str() {
            "connection_init" if self.init_received => Action::Close(
                close_code::TOO_MANY_INIT_REQUESTS,
                "too many initialisation requests",
            ),
            "connection_init" => {
                self.init_received = true;
                Action::Forward(message.encode())
            }
            "ping" => Action::Reply(r#"{"type":"pong"}"#.to_owned()),
            "pong" => Action::Ignore,
            "subscribe" if !self.acknowledged => Action::Close(
                close_code::NOT_INITIALISED,
                "the connection is not initialised",
            ),
            "subscribe" => {
                let Some(client_id) = message.id.take() else {
                    return invalid;
                };
                if client_id.len() > self.max_id_bytes {
                    return Action::Close(close_code::REJECTED, "the ID is too long");
                }
                if self.by_client.contains_key(&client_id) {
                    return Action::Close(close_code::DUPLICATE_ID, "the ID is in use");
                }
                if self.by_client.len() >= self.max_operations {
                    return Action::Reply(too_many_subscriptions(&client_id));
                }
                self.last_id += 1;
                let library_id = self.last_id.to_string();
                self.by_client.insert(client_id.clone(), library_id.clone());
                self.by_library.insert(library_id.clone(), client_id);
                message.id = Some(library_id);
                Action::Forward(message.encode())
            }
            "complete" => {
                let Some(client_id) = message.id.take() else {
                    return invalid;
                };
                let Some(library_id) = self.by_client.remove(&client_id) else {
                    return Action::Ignore;
                };
                self.by_library.remove(&library_id);
                message.id = Some(library_id);
                Action::Forward(message.encode())
            }
            _ => invalid,
        }
    }

    /// Restores the client's ID. `None` drops a message of an operation that
    /// the client has already completed.
    fn outgoing(&mut self, text: &str) -> Option<String> {
        let mut message: Envelope = serde_json::from_str(text).ok()?;
        if message.kind == "connection_ack" {
            self.acknowledged = true;
        }
        if let Some(library_id) = message.id.take() {
            let client_id = self.by_library.get(&library_id)?.clone();
            if message.kind == "complete" {
                self.by_library.remove(&library_id);
                self.by_client.remove(&client_id);
            }
            message.id = Some(client_id);
        }
        Some(message.encode())
    }
}

fn too_many_subscriptions(id: &str) -> String {
    serde_json::json!({
        "type": "error",
        "id": id,
        "payload": [{
            "message": "too many subscriptions on this connection",
            "extensions": { "code": ErrorCode::TooManySubscriptions.as_str() },
        }],
    })
    .to_string()
}

fn offers_protocol(headers: &HeaderMap) -> bool {
    headers
        .get_all(header::SEC_WEBSOCKET_PROTOCOL)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(','))
        .any(|protocol| protocol.trim() == WS_SUBPROTOCOL)
}

/// What the client sends, and the queue from the session to the library.
///
/// The queue has one slot, and the client is read only through [`Self::read`]:
/// only as fast as the library takes over, or a client that starts and cancels
/// operations could queue without bound.
struct ClientInput<S> {
    client: S,
    library: mpsc::Sender<Message>,
}

impl<S: Stream + Unpin> ClientInput<S> {
    fn new(client: S) -> (Self, mpsc::Receiver<Message>) {
        let (library, queued) = mpsc::channel(0);
        (Self { client, library }, queued)
    }

    /// The next item from the client, read only once the queue has room.
    async fn read(&mut self) -> Option<S::Item> {
        // A library that has gone is noticed when a message is forwarded.
        let _ = poll_fn(|cx| self.library.poll_ready(cx)).await;
        self.client.next().await
    }

    /// Queues a message; `false` if it cannot be taken.
    fn forward(&mut self, text: String) -> bool {
        self.library.try_send(Message::Text(text.into())).is_ok()
    }

    /// Discards what the client still sends, until it closes.
    async fn drain<T, E>(&mut self)
    where
        S: Stream<Item = Result<T, E>>,
    {
        while let Some(Ok(_)) = self.client.next().await {}
    }
}

/// The library's protocol value, which can only be made by its extractor.
async fn library_protocol() -> Result<GraphQLProtocol, StatusCode> {
    let mut parts = axum::http::Request::new(()).into_parts().0;
    parts.headers.insert(
        header::SEC_WEBSOCKET_PROTOCOL,
        HeaderValue::from_static(WS_SUBPROTOCOL),
    );
    GraphQLProtocol::from_request_parts(&mut parts, &()).await
}

pub(crate) async fn handle<E: Executor>(
    State(state): State<Arc<AppState<E>>>,
    headers: HeaderMap,
    upgrade: WebSocketUpgrade,
) -> Response {
    if !offers_protocol(&headers) {
        return (StatusCode::BAD_REQUEST, "unsupported WebSocket subprotocol").into_response();
    }
    let protocol = match library_protocol().await {
        Ok(protocol) => protocol,
        Err(status) => return status.into_response(),
    };
    let Some((ticket, evicted)) = state.sockets.admit() else {
        return (StatusCode::SERVICE_UNAVAILABLE, "too many connections").into_response();
    };
    upgrade
        .max_message_size(state.limits.max_message_bytes)
        .max_frame_size(state.limits.max_message_bytes)
        .protocols([WS_SUBPROTOCOL])
        .on_upgrade(move |socket| serve(socket, state, protocol, ticket, evicted))
}

async fn send(sink: &mut SplitSink<WebSocket, Message>, message: Message, limit: Duration) -> bool {
    matches!(timeout(limit, sink.send(message)).await, Ok(Ok(())))
}

/// Sends to a client that may not be acknowledged yet. Such a socket stops
/// waiting for a client that does not read as soon as it is evicted.
async fn send_unless_evicted(
    sink: &mut SplitSink<WebSocket, Message>,
    message: Message,
    limit: Duration,
    evicted: &mut oneshot::Receiver<()>,
    acknowledged: bool,
) -> bool {
    tokio::select! {
        sent = send(sink, message, limit) => sent,
        Ok(()) = evicted, if !acknowledged => false,
    }
}

async fn serve<E: Executor>(
    socket: WebSocket,
    state: Arc<AppState<E>>,
    protocol: GraphQLProtocol,
    ticket: Ticket,
    mut evicted: oneshot::Receiver<()>,
) {
    // Held until the acknowledgement, or until the connection ends without one.
    let mut ticket = Some(ticket);
    let mut _connection = None;
    let mut drain = CLOSE_DRAIN;
    let limits = state.limits.clone();
    let (mut sink, stream) = socket.split();
    let (mut input, from_session) = ClientInput::new(stream);
    let (library_sink, mut from_library) = mpsc::channel::<Message>(0);
    let expires_at = Arc::new(OnceLock::<SystemTime>::new());

    let on_init = {
        let authenticator = state.authenticator.clone();
        let allow_anonymous = state.allow_anonymous;
        let expires_at = expires_at.clone();
        move |payload: serde_json::Value| async move {
            let token = payload.get(CONNECTION_INIT_KEY).map(|value| {
                value
                    .as_str()
                    .ok_or(AuthError::Invalid)
                    .and_then(BearerToken::parse)
            });
            let principal = authenticate(authenticator.as_ref(), allow_anonymous, token).await?;
            let mut data = Data::default();
            if let Some(principal) = principal {
                if let Some(at) = principal.expires_at {
                    // Set once: there is one init per connection.
                    let _ = expires_at.set(at);
                }
                data.insert(principal);
            }
            Ok::<_, async_graphql::Error>(data)
        }
    };
    let mut library = pin!(
        GraphQLWebSocket::new_with_pair(
            library_sink,
            from_session.map(Ok::<_, axum::Error>),
            state.executor.clone(),
            protocol,
        )
        .on_connection_init(on_init)
        .serve()
    );

    let mut session = Session {
        max_operations: limits.max_subscriptions_per_connection,
        max_id_bytes: limits.max_operation_id_bytes,
        ..Session::default()
    };
    let started = Instant::now();
    let init_deadline = started + limits.init_timeout;
    let mut idle_deadline = started + limits.idle_timeout;
    let mut expiry: Option<Instant> = None;
    let mut library_done = false;

    let close = loop {
        // Nothing may be delivered after the token has expired.
        if expiry.is_some_and(|at| at <= Instant::now()) {
            break Some((close_code::TOKEN_EXPIRED, "the token has expired"));
        }
        tokio::select! {
            () = sleep_until(expiry.unwrap_or(started)), if expiry.is_some() => {}
            Ok(()) = &mut evicted, if !session.acknowledged => {
                drain = EVICTED_DRAIN;
                break Some(EVICTED);
            }
            () = sleep_until(init_deadline), if !session.acknowledged => {
                break Some((close_code::INIT_TIMEOUT, "connection initialisation timeout"));
            }
            () = sleep_until(idle_deadline) => {
                break Some((close_code::IDLE_TIMEOUT, "timeout"));
            }
            () = &mut library, if !library_done => library_done = true,
            incoming = input.read() => {
                let action = match incoming {
                    Some(Ok(message @ (Message::Text(_) | Message::Binary(_)))) => {
                        session.incoming(&message.into_data())
                    }
                    Some(Ok(Message::Close(_))) | None => break None,
                    Some(Ok(_)) => Action::Ignore,
                    // Above all an oversized message.
                    Some(Err(_)) => break Some((close_code::MESSAGE_TOO_BIG, "message not accepted")),
                };
                idle_deadline = Instant::now() + limits.idle_timeout;
                match action {
                    Action::Forward(text) => {
                        if !input.forward(text) {
                            break None;
                        }
                    }
                    Action::Reply(text) => {
                        let reply = Message::Text(text.into());
                        let wait = limits.idle_timeout;
                        let acknowledged = session.acknowledged;
                        if !send_unless_evicted(&mut sink, reply, wait, &mut evicted, acknowledged)
                            .await
                        {
                            break None;
                        }
                    }
                    Action::Close(code, reason) => break Some((code, reason)),
                    Action::Ignore => {}
                }
            }
            outgoing = from_library.next() => {
                let message = match outgoing {
                    Some(Message::Text(text)) => match session.outgoing(&text) {
                        Some(text) => Message::Text(text.into()),
                        None => continue,
                    },
                    // The library rejects a token with a close frame.
                    // It may quote the message, which makes it too long to send.
                    Some(Message::Close(frame)) => {
                        let frame = frame.map(|frame| {
                            let mut reason = frame.reason.as_str().to_owned();
                            shorten(&mut reason, MAX_CLOSE_REASON);
                            CloseFrame {
                                code: frame.code,
                                reason: reason.into(),
                            }
                        });
                        let close = Message::Close(frame);
                        let wait = limits.idle_timeout;
                        let acknowledged = session.acknowledged;
                        send_unless_evicted(&mut sink, close, wait, &mut evicted, acknowledged)
                            .await;
                        break None;
                    }
                    Some(_) => continue,
                    None => break None,
                };
                // The token may have expired while this message was awaited.
                if expiry.is_some_and(|at| at <= Instant::now()) {
                    continue;
                }
                // Eviction and acknowledgement exclude each other: whichever
                // of the two comes first decides.
                if session.acknowledged && let Some(ticket) = ticket.take() {
                    let Some(connection) = ticket.acknowledge() else {
                        drain = EVICTED_DRAIN;
                        break Some(EVICTED);
                    };
                    _connection = Some(connection);
                }
                if session.acknowledged && expiry.is_none() {
                    expiry = expires_at.get().map(|at| {
                        Instant::now()
                            + at.duration_since(SystemTime::now()).unwrap_or_default()
                    });
                    // The acknowledgement is still sent if the token is expiring now.
                }
                if !send(&mut sink, message, limits.idle_timeout).await {
                    break None;
                }
            }
        }
    };

    if let Some((code, reason)) = close {
        let frame = CloseFrame {
            code,
            reason: reason.into(),
        };
        send(&mut sink, Message::Close(Some(frame)), drain).await;
    }
    // Reading until the client closes keeps the close frame from being lost.
    let _ = timeout(drain, input.drain()).await;
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use futures_util::stream;

    use super::*;

    #[tokio::test]
    async fn the_client_is_not_read_while_the_library_is_busy() {
        let read = AtomicUsize::new(0);
        let client = stream::iter(0..1000).inspect(|_| {
            read.fetch_add(1, Ordering::Relaxed);
        });
        let (mut input, mut library) = ClientInput::new(client);
        let patience = Duration::from_millis(50);

        // The library takes nothing: one message is queued and reading stops.
        while let Ok(Some(_)) = timeout(patience, input.read()).await {
            assert!(input.forward(String::new()));
        }
        assert_eq!(read.load(Ordering::Relaxed), 1);

        // It takes that one, and the next item is read.
        assert!(library.next().await.is_some());
        let next = timeout(patience, input.read()).await;
        assert_eq!(next.ok().flatten(), Some(1));
    }
}
