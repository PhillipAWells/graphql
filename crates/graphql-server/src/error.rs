//! Error codes, and the schema extension that masks errors and bounds execution.

use std::{sync::Arc, time::Duration};

use async_graphql::{
    ErrorExtensionValues, ErrorExtensions, Response, ServerError,
    async_trait::async_trait,
    extensions::{Extension, ExtensionContext, ExtensionFactory, NextExecute, NextSubscribe},
};
use futures_util::{StreamExt, stream::BoxStream};

const CODE_KEY: &str = "code";

/// The values of `extensions.code`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum ErrorCode {
    /// No valid credential.
    Unauthenticated,
    /// The caller may not do this.
    Forbidden,
    /// The input is not acceptable.
    BadUserInput,
    /// The WebSocket has no free subscription slot.
    TooManySubscriptions,
    /// The server gave up.
    Timeout,
    /// Anything the client should not see.
    Internal,
}

impl ErrorCode {
    /// Every code.
    pub const ALL: [Self; 6] = [
        Self::Unauthenticated,
        Self::Forbidden,
        Self::BadUserInput,
        Self::TooManySubscriptions,
        Self::Timeout,
        Self::Internal,
    ];

    /// The text sent to clients.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Unauthenticated => "UNAUTHENTICATED",
            Self::Forbidden => "FORBIDDEN",
            Self::BadUserInput => "BAD_USER_INPUT",
            Self::TooManySubscriptions => "TOO_MANY_SUBSCRIPTIONS",
            Self::Timeout => "TIMEOUT",
            Self::Internal => "INTERNAL",
        }
    }
}

/// A resolver error whose message reaches the client.
///
/// Resolver errors without a code are replaced by a generic `INTERNAL` error.
pub fn coded_error(code: ErrorCode, message: impl Into<String>) -> async_graphql::Error {
    async_graphql::Error::new(message).extend_with(|_, values| values.set(CODE_KEY, code.as_str()))
}

fn coded_values(code: ErrorCode) -> ErrorExtensionValues {
    let mut values = ErrorExtensionValues::default();
    values.set(CODE_KEY, code.as_str());
    values
}

pub(crate) type InternalErrorHook = Arc<dyn Fn(&ServerError) + Send + Sync>;

/// Part of every schema the builder finishes, so both transports behave alike.
#[derive(Clone)]
pub(crate) struct Protection {
    pub(crate) timeout: Duration,
    pub(crate) on_internal_error: Option<InternalErrorHook>,
}

impl Protection {
    fn mask(&self, error: &mut ServerError) {
        let coded = error
            .extensions
            .as_ref()
            .is_some_and(|values| values.get(CODE_KEY).is_some());
        if coded {
            return;
        }
        if let Some(hook) = &self.on_internal_error {
            hook(error);
        }
        error.message = "internal server error".to_owned();
        error.source = None;
        error.extensions = Some(coded_values(ErrorCode::Internal));
    }
}

impl ExtensionFactory for Protection {
    fn create(&self) -> Arc<dyn Extension> {
        Arc::new(self.clone())
    }
}

#[async_trait]
impl Extension for Protection {
    // Runs once parsing and validation have passed, so every error is from execution.
    async fn execute(
        &self,
        ctx: &ExtensionContext<'_>,
        operation_name: Option<&str>,
        next: NextExecute<'_>,
    ) -> Response {
        let Ok(mut response) =
            tokio::time::timeout(self.timeout, next.run(ctx, operation_name)).await
        else {
            let mut error = ServerError::new("the request took too long", None);
            error.extensions = Some(coded_values(ErrorCode::Timeout));
            return Response::from_errors(vec![error]);
        };
        for error in &mut response.errors {
            self.mask(error);
        }
        response
    }

    // A subscription resolver that fails never reaches `execute`. Parse and
    // validation errors have neither a path nor a source and pass unchanged.
    fn subscribe<'s>(
        &self,
        ctx: &ExtensionContext<'_>,
        stream: BoxStream<'s, Response>,
        next: NextSubscribe<'_>,
    ) -> BoxStream<'s, Response> {
        let protection = self.clone();
        next.run(ctx, stream)
            .map(move |mut response| {
                for error in &mut response.errors {
                    if !error.path.is_empty() || error.source.is_some() {
                        protection.mask(error);
                    }
                }
                response
            })
            .boxed()
    }
}
