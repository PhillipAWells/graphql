//! A GraphQL server on [`async_graphql`] and [`axum`] with secure defaults.
//!
//! * Every HTTP request and WebSocket connection is authenticated unless
//!   anonymous access is switched on.
//! * Queries and mutations are `POST /graphql`; subscriptions use
//!   `graphql-transport-ws` on `/graphql/ws`.
//! * Depth, complexity, size, time and connection [`Limits`] apply by default.
//! * Errors from resolvers that carry no code reach the client as `INTERNAL`.
//! * Introspection and field suggestions are off.
//!
//! Start at [`GraphqlServer::builder`].

mod auth;
mod config;
mod error;
mod events;
mod guard;
mod http;
#[cfg(feature = "jwt")]
pub mod jwt;
mod sdl;
mod server;
mod ws;

pub use auth::{AuthError, Authenticator, BearerToken, Principal};
pub use config::{HTTP_PATH, Limits, WS_PATH};
pub use error::{ErrorCode, coded_error};
pub use events::Topic;
pub use guard::{RequireAuth, RequireRole};
pub use sdl::export_sdl;
pub use server::{GraphqlServer, GraphqlServerBuilder};
