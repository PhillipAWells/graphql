//! Limits and the wire contract shared with the clients.

use std::time::Duration;

/// Path of queries and mutations.
pub const HTTP_PATH: &str = "/graphql";

/// Path of subscriptions.
pub const WS_PATH: &str = "/graphql/ws";

pub(crate) const WS_SUBPROTOCOL: &str = "graphql-transport-ws";

pub(crate) const CONNECTION_INIT_KEY: &str = "authorization";

pub(crate) const BEARER_SCHEME: &str = "Bearer";

/// Depth needed by the standard introspection query.
pub(crate) const INTROSPECTION_DEPTH: usize = 16;

/// WebSocket close codes.
pub(crate) mod close_code {
    pub(crate) const REJECTED: u16 = 1002;
    pub(crate) const MESSAGE_TOO_BIG: u16 = 1009;
    pub(crate) const NOT_INITIALISED: u16 = 1011;
    pub(crate) const IDLE_TIMEOUT: u16 = 3008;
    pub(crate) const TOKEN_EXPIRED: u16 = 4402;
    pub(crate) const INIT_TIMEOUT: u16 = 4408;
    pub(crate) const DUPLICATE_ID: u16 = 4409;
    pub(crate) const TOO_MANY_INIT_REQUESTS: u16 = 4429;
}

/// Resource limits. The defaults are meant for a public server.
///
/// ```
/// let mut limits = pawells_graphql_server::Limits::default();
/// limits.max_depth = 8;
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Limits {
    /// Deepest field nesting of an operation. Raised to 16 while introspection is on.
    pub max_depth: usize,
    /// Highest complexity of an operation.
    pub max_complexity: usize,
    /// Most directives on one field.
    pub max_directives: usize,
    /// Deepest recursion of selection sets, fragments included.
    pub max_recursion: usize,
    /// Largest HTTP request body in bytes.
    pub max_body_bytes: usize,
    /// Largest WebSocket message in bytes.
    pub max_message_bytes: usize,
    /// Longest time for an HTTP request, or for one execution on a WebSocket.
    pub request_timeout: Duration,
    /// Most running operations on one WebSocket.
    pub max_subscriptions_per_connection: usize,
    /// Most open WebSockets.
    pub max_connections: usize,
    /// Time a WebSocket has to be acknowledged.
    pub init_timeout: Duration,
    /// Time a WebSocket may send nothing. Also bounds each send to a client.
    pub idle_timeout: Duration,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            max_depth: 12,
            max_complexity: 1000,
            max_directives: 8,
            max_recursion: 32,
            max_body_bytes: 131_072,
            max_message_bytes: 131_072,
            request_timeout: Duration::from_secs(30),
            max_subscriptions_per_connection: 32,
            max_connections: 1024,
            init_timeout: Duration::from_secs(10),
            idle_timeout: Duration::from_secs(60),
        }
    }
}
