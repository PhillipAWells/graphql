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

/// Resource limits of one request and of the open sockets.
///
/// The limits bound what one request or socket can cost. They are not rate
/// limiting: they do not bound how often a client asks, or what a resolver
/// does. The documentation of the crate lists what is not covered.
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
    /// Deepest nesting of brackets in the query text, strings and comments
    /// apart. Checked before parsing.
    ///
    /// Raise it with care. The parser recurses once or more for every level,
    /// on the stack of a worker thread, and a stack overflow ends the whole
    /// process.
    pub max_nesting: usize,
    /// Most fields, spreads, inline fragments, directives and variable uses,
    /// with fragments expanded, summed over every operation and fragment
    /// definition.
    pub max_selections: usize,
    /// Most arguments on one field or directive.
    pub max_arguments: usize,
    /// Most bytes of argument values, roughly, with variables substituted and
    /// counted once for each use, summed like `max_selections`.
    pub max_input_bytes: usize,
    /// Most variables of one operation.
    pub max_variables: usize,
    /// Most operations in one document.
    pub max_operations: usize,
    /// Most fragment definitions in one document.
    pub max_fragments: usize,
    /// Longest name of an operation, fragment, field, alias, argument,
    /// directive, variable or type in a document.
    pub max_name_length: usize,
    /// Most errors reported for a document that is refused, at least one.
    pub max_errors: usize,
    /// Longest message of such an error, in bytes.
    pub max_error_message_bytes: usize,
    /// Largest HTTP request body in bytes.
    pub max_body_bytes: usize,
    /// Largest WebSocket message in bytes.
    pub max_message_bytes: usize,
    /// Longest time for an HTTP request, or for one execution on a WebSocket.
    pub request_timeout: Duration,
    /// Most running operations on one WebSocket.
    pub max_subscriptions_per_connection: usize,
    /// Longest operation ID a WebSocket client may choose, in bytes.
    pub max_operation_id_bytes: usize,
    /// Most open WebSockets.
    pub max_connections: usize,
    /// Most open WebSockets that have not been acknowledged yet. When this or
    /// `max_connections` is full, a new socket closes the oldest of them with
    /// 4408 and takes its place.
    pub max_unacknowledged_connections: usize,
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
            max_nesting: 64,
            max_selections: 10_000,
            max_arguments: 64,
            max_input_bytes: 4_194_304,
            max_variables: 100,
            max_operations: 10,
            max_fragments: 128,
            max_name_length: 256,
            max_errors: 50,
            max_error_message_bytes: 1024,
            max_body_bytes: 131_072,
            max_message_bytes: 131_072,
            request_timeout: Duration::from_secs(30),
            max_subscriptions_per_connection: 32,
            max_operation_id_bytes: 128,
            max_connections: 1024,
            max_unacknowledged_connections: 128,
            init_timeout: Duration::from_secs(10),
            idle_timeout: Duration::from_secs(60),
        }
    }
}
