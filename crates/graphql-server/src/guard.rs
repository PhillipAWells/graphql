//! Field guards.

use async_graphql::{Context, Guard, Result};

use crate::{ErrorCode, Principal, coded_error};

fn principal<'a>(ctx: &Context<'a>) -> Result<&'a Principal> {
    ctx.data_opt::<Principal>()
        .ok_or_else(|| coded_error(ErrorCode::Unauthenticated, "authentication is required"))
}

/// Allows authenticated callers: `#[graphql(guard = "RequireAuth")]`.
///
/// Only needed when anonymous access is on.
#[derive(Debug, Clone, Copy)]
pub struct RequireAuth;

impl Guard for RequireAuth {
    async fn check(&self, ctx: &Context<'_>) -> Result<()> {
        principal(ctx).map(|_| ())
    }
}

/// Allows callers with a role: `#[graphql(guard = "RequireRole::new(\"admin\")")]`.
#[derive(Debug, Clone)]
pub struct RequireRole(String);

impl RequireRole {
    /// Requires `role`.
    pub fn new(role: impl Into<String>) -> Self {
        Self(role.into())
    }
}

impl Guard for RequireRole {
    async fn check(&self, ctx: &Context<'_>) -> Result<()> {
        if principal(ctx)?.has_role(&self.0) {
            Ok(())
        } else {
            Err(coded_error(ErrorCode::Forbidden, "permission denied"))
        }
    }
}
