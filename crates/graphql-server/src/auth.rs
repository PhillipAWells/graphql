//! Who is calling.

use std::{fmt, future::Future, time::SystemTime};

use futures_util::future::BoxFuture;

use crate::config::BEARER_SCHEME;

/// A token sent by a client. `Debug` does not show it.
#[derive(Clone)]
pub struct BearerToken(String);

impl BearerToken {
    /// Wraps a token, without the `Bearer` scheme.
    pub fn new(token: impl Into<String>) -> Self {
        Self(token.into())
    }

    /// The token itself. Do not log it.
    pub fn expose(&self) -> &str {
        &self.0
    }

    /// Reads `Bearer <token>`.
    pub(crate) fn parse(value: &str) -> Result<Self, AuthError> {
        let (scheme, token) = value.split_once(' ').ok_or(AuthError::Invalid)?;
        if !scheme.eq_ignore_ascii_case(BEARER_SCHEME)
            || token.is_empty()
            || token.contains(char::is_whitespace)
        {
            return Err(AuthError::Invalid);
        }
        Ok(Self::new(token))
    }
}

impl fmt::Debug for BearerToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("BearerToken(<redacted>)")
    }
}

/// An authenticated caller. Resolvers read it with `ctx.data_opt::<Principal>()`.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Principal {
    /// Stable identifier of the caller.
    pub subject: String,
    /// Roles checked by [`RequireRole`](crate::RequireRole).
    pub roles: Vec<String>,
    /// When the credential stops being valid. A WebSocket is closed then.
    pub expires_at: Option<SystemTime>,
}

impl Principal {
    /// A caller without roles whose credential does not expire.
    pub fn new(subject: impl Into<String>) -> Self {
        Self {
            subject: subject.into(),
            roles: Vec::new(),
            expires_at: None,
        }
    }

    /// Adds a role.
    #[must_use]
    pub fn with_role(mut self, role: impl Into<String>) -> Self {
        self.roles.push(role.into());
        self
    }

    /// Sets when the credential stops being valid.
    #[must_use]
    pub fn with_expiry(mut self, expires_at: SystemTime) -> Self {
        self.expires_at = Some(expires_at);
        self
    }

    /// Whether the caller has the role.
    pub fn has_role(&self, role: &str) -> bool {
        self.roles.iter().any(|candidate| candidate == role)
    }

    fn is_expired(&self) -> bool {
        self.expires_at.is_some_and(|at| at <= SystemTime::now())
    }
}

/// Why a caller was refused. The messages are sent to clients and never hold the token.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum AuthError {
    /// No token was sent.
    #[error("authentication is required")]
    Missing,
    /// The token is malformed or was not accepted.
    #[error("the token is not valid")]
    Invalid,
    /// The token was valid once.
    #[error("the token has expired")]
    Expired,
    /// The token could not be checked.
    #[error("authentication is unavailable")]
    Unavailable,
}

/// Turns a token into a [`Principal`].
///
/// The future is dropped if the request or connection runs out of time.
pub trait Authenticator: Send + Sync + 'static {
    /// Checks the token.
    fn authenticate(
        &self,
        token: &BearerToken,
    ) -> impl Future<Output = Result<Principal, AuthError>> + Send;
}

/// [`Authenticator`] behind a pointer.
pub(crate) trait ErasedAuthenticator: Send + Sync {
    fn authenticate_boxed<'a>(
        &'a self,
        token: &'a BearerToken,
    ) -> BoxFuture<'a, Result<Principal, AuthError>>;
}

impl<T: Authenticator> ErasedAuthenticator for T {
    fn authenticate_boxed<'a>(
        &'a self,
        token: &'a BearerToken,
    ) -> BoxFuture<'a, Result<Principal, AuthError>> {
        Box::pin(self.authenticate(token))
    }
}

/// The policy of both transports: an invalid token is always refused, a missing
/// one only unless anonymous access is allowed.
pub(crate) async fn authenticate(
    authenticator: &dyn ErasedAuthenticator,
    allow_anonymous: bool,
    token: Option<Result<BearerToken, AuthError>>,
) -> Result<Option<Principal>, AuthError> {
    let Some(token) = token else {
        return if allow_anonymous {
            Ok(None)
        } else {
            Err(AuthError::Missing)
        };
    };
    let principal = authenticator.authenticate_boxed(&token?).await?;
    if principal.is_expired() {
        return Err(AuthError::Expired);
    }
    Ok(Some(principal))
}
