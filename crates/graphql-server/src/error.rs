//! Error codes, and the schema extension that checks documents, masks errors and
//! bounds execution.

use std::sync::Arc;

use async_graphql::{
    ErrorExtensionValues, ErrorExtensions, Request, Response, ServerError, ServerResult,
    ValidationResult,
    async_trait::async_trait,
    extensions::{
        Extension, ExtensionContext, ExtensionFactory, NextExecute, NextPrepareRequest,
        NextSubscribe, NextValidation,
    },
};
use futures_util::{StreamExt, stream::BoxStream};

use crate::{Limits, document};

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

/// Cuts a message to at most `max` bytes, marking the cut where there is room.
pub(crate) fn shorten(message: &mut String, max: usize) {
    const MARK: &str = "...";
    if message.len() <= max {
        return;
    }
    let mut end = max.saturating_sub(MARK.len());
    while !message.is_char_boundary(end) {
        end -= 1;
    }
    message.truncate(end);
    if max >= MARK.len() {
        message.push_str(MARK);
    }
}

pub(crate) type InternalErrorHook = Arc<dyn Fn(&ServerError) + Send + Sync>;

/// Part of every schema the builder finishes, so both transports behave alike.
#[derive(Clone)]
pub(crate) struct Protection {
    pub(crate) limits: Limits,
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
    // Runs before the library parses, validates or measures the document, on
    // both transports. The document parsed here is the one the library uses.
    async fn prepare_request(
        &self,
        ctx: &ExtensionContext<'_>,
        request: Request,
        next: NextPrepareRequest<'_>,
    ) -> ServerResult<Request> {
        let mut request = next.run(ctx, request).await?;
        match document::check(&ctx.schema_env.registry, &mut request, &self.limits) {
            Ok(()) => Ok(request),
            // A parse error quotes the line it is on.
            Err(mut error) => {
                shorten(&mut error.message, self.limits.max_error_message_bytes);
                Err(error)
            }
        }
    }

    // The library reports every error it finds, and quotes values in full.
    async fn validation(
        &self,
        ctx: &ExtensionContext<'_>,
        next: NextValidation<'_>,
    ) -> Result<ValidationResult, Vec<ServerError>> {
        next.run(ctx).await.map_err(|mut errors| {
            errors.truncate(self.limits.max_errors.max(1));
            for error in &mut errors {
                shorten(&mut error.message, self.limits.max_error_message_bytes);
            }
            errors
        })
    }

    // Runs once parsing and validation have passed, so every error is from execution.
    async fn execute(
        &self,
        ctx: &ExtensionContext<'_>,
        operation_name: Option<&str>,
        next: NextExecute<'_>,
    ) -> Response {
        let Ok(mut response) =
            tokio::time::timeout(self.limits.request_timeout, next.run(ctx, operation_name)).await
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
