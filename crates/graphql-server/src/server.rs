//! Assembles the schema and the router.

use std::sync::Arc;

use async_graphql::{ObjectType, Schema, SchemaBuilder, ServerError, SubscriptionType};
use axum::{
    Router,
    routing::{get, post},
};
use tokio::sync::Semaphore;

use crate::{
    Authenticator, HTTP_PATH, Limits, WS_PATH,
    auth::ErasedAuthenticator,
    config::INTROSPECTION_DEPTH,
    error::{InternalErrorHook, Protection},
    http, ws,
};

/// What the handlers share.
pub(crate) struct AppState<E> {
    pub(crate) executor: E,
    pub(crate) authenticator: Arc<dyn ErasedAuthenticator>,
    pub(crate) allow_anonymous: bool,
    pub(crate) limits: Limits,
    pub(crate) connections: Arc<Semaphore>,
}

/// Entry point of the crate.
#[derive(Debug)]
pub struct GraphqlServer;

impl GraphqlServer {
    /// Starts from an unfinished schema, so that limits and error masking
    /// cannot be left out.
    pub fn builder<Q, M, S>(
        schema: SchemaBuilder<Q, M, S>,
        authenticator: impl Authenticator,
    ) -> GraphqlServerBuilder<Q, M, S> {
        GraphqlServerBuilder {
            schema,
            authenticator: Arc::new(authenticator),
            limits: Limits::default(),
            allow_anonymous: false,
            introspection: false,
            on_internal_error: None,
        }
    }
}

/// Settings of a server.
#[must_use]
pub struct GraphqlServerBuilder<Q, M, S> {
    schema: SchemaBuilder<Q, M, S>,
    authenticator: Arc<dyn ErasedAuthenticator>,
    limits: Limits,
    allow_anonymous: bool,
    introspection: bool,
    on_internal_error: Option<InternalErrorHook>,
}

impl<Q, M, S> GraphqlServerBuilder<Q, M, S>
where
    Q: ObjectType + 'static,
    M: ObjectType + 'static,
    S: SubscriptionType + 'static,
{
    /// Replaces the default limits.
    pub fn limits(mut self, limits: Limits) -> Self {
        self.limits = limits;
        self
    }

    /// Lets requests without a token through. Guards then protect fields.
    /// A token that is not valid is still refused.
    pub fn allow_anonymous(mut self, allow: bool) -> Self {
        self.allow_anonymous = allow;
        self
    }

    /// Switches introspection and field suggestions on.
    pub fn introspection(mut self, enabled: bool) -> Self {
        self.introspection = enabled;
        self
    }

    /// Receives each error before it is replaced by `INTERNAL`. The crate logs nothing.
    pub fn on_internal_error(
        mut self,
        hook: impl Fn(&ServerError) + Send + Sync + 'static,
    ) -> Self {
        self.on_internal_error = Some(Arc::new(hook));
        self
    }

    /// Finishes the schema and returns it with a router that serves
    /// [`HTTP_PATH`] and [`WS_PATH`].
    pub fn build(self) -> (Router, Schema<Q, M, S>) {
        let limits = self.limits;
        let max_depth = if self.introspection {
            limits.max_depth.max(INTROSPECTION_DEPTH)
        } else {
            limits.max_depth
        };
        let mut builder = self
            .schema
            .limit_depth(max_depth)
            .limit_complexity(limits.max_complexity)
            .limit_directives(limits.max_directives)
            .limit_recursive_depth(limits.max_recursion)
            .extension(Protection {
                timeout: limits.request_timeout,
                on_internal_error: self.on_internal_error,
            });
        if !self.introspection {
            builder = builder.disable_introspection().disable_suggestions();
        }
        let schema = builder.finish();

        let state = Arc::new(AppState {
            executor: schema.clone(),
            authenticator: self.authenticator,
            allow_anonymous: self.allow_anonymous,
            connections: Arc::new(Semaphore::new(
                limits.max_connections.min(Semaphore::MAX_PERMITS),
            )),
            limits,
        });
        let router = Router::new()
            .route(HTTP_PATH, post(http::handle::<Schema<Q, M, S>>))
            .route(WS_PATH, get(ws::handle::<Schema<Q, M, S>>))
            .with_state(state);
        (router, schema)
    }
}
