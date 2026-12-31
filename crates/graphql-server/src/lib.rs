//! A GraphQL server on [`async_graphql`] and [`axum`] with secure defaults.
//!
//! * Every HTTP request and WebSocket connection is authenticated unless
//!   anonymous access is switched on.
//! * Queries and mutations are `POST /graphql`; subscriptions use
//!   `graphql-transport-ws` on `/graphql/ws`.
//! * Depth, complexity, size, time and connection [`Limits`] apply by default.
//!   Documents that are cheap to send and expensive to check, such as fragments
//!   that expand exponentially, are refused before `async-graphql` validates them.
//! * A subscription selects exactly one root field.
//! * Errors from resolvers that carry no code reach the client as `INTERNAL`.
//! * Introspection and field suggestions are off.
//!
//! The limits bound the cost of one request or socket. They do not replace
//! rate limiting, a limit on HTTP connections or timeouts for reading headers,
//! and they know nothing about what a resolver costs: declare `complexity` on
//! list fields and cap page sizes. The README lists what is not covered.
//!
//! Start at [`GraphqlServer::builder`].

mod auth;
mod config;
mod document;
mod error;
mod events;
mod guard;
mod http;
#[cfg(feature = "jwt")]
pub mod jwt;
mod sdl;
mod server;
mod sockets;
mod ws;

pub use auth::{AuthError, Authenticator, BearerToken, Principal};
pub use config::{HTTP_PATH, Limits, WS_PATH};
pub use error::{ErrorCode, coded_error};
pub use events::Topic;
pub use guard::{RequireAuth, RequireRole};
pub use sdl::export_sdl;
pub use server::{GraphqlServer, GraphqlServerBuilder};
