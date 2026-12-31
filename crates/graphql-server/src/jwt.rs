//! JWT authentication with keys supplied by the application. No key is fetched
//! over the network.

use std::time::{Duration, UNIX_EPOCH};

use jsonwebtoken::{AlgorithmFamily, Validation, decode, decode_header, errors::ErrorKind};
use serde_json::{Map, Value};

pub use jsonwebtoken::{Algorithm, DecodingKey};

use crate::{AuthError, Authenticator, BearerToken, Principal};

const DEFAULT_LEEWAY: Duration = Duration::from_secs(30);

/// Why an authenticator could not be set up.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum JwtConfigError {
    /// The allowlist is empty.
    #[error("no algorithm is allowed")]
    NoAlgorithm,
    /// HMAC algorithms and keys are not accepted.
    #[error("only asymmetric algorithms are accepted")]
    Symmetric,
    /// The key fits none of the allowed algorithms.
    #[error("the key fits no allowed algorithm")]
    UnusableKey,
    /// A key with this ID was already added.
    #[error("the key ID is already in use")]
    DuplicateKeyId,
}

/// Accepts JWTs that are signed by one of its keys with an allowed algorithm
/// and carry `exp`, `iss`, `aud` and `sub`. `nbf` is checked when present.
///
/// The principal expires at `exp` plus the leeway.
#[derive(Debug)]
pub struct JwtAuthenticator {
    issuer: String,
    audience: String,
    algorithms: Vec<Algorithm>,
    keys: Vec<(String, DecodingKey)>,
    roles_claim: String,
    leeway: Duration,
}

impl JwtAuthenticator {
    /// Sets who must have issued the tokens, whom they must be for and which
    /// algorithms are allowed. Add keys with [`with_key`](Self::with_key);
    /// without one every token is refused.
    pub fn new(
        issuer: impl Into<String>,
        audience: impl Into<String>,
        algorithms: &[Algorithm],
    ) -> Result<Self, JwtConfigError> {
        if algorithms.is_empty() {
            return Err(JwtConfigError::NoAlgorithm);
        }
        if algorithms
            .iter()
            .any(|algorithm| algorithm.family() == AlgorithmFamily::Hmac)
        {
            return Err(JwtConfigError::Symmetric);
        }
        Ok(Self {
            issuer: issuer.into(),
            audience: audience.into(),
            algorithms: algorithms.to_vec(),
            keys: Vec::new(),
            roles_claim: "roles".to_owned(),
            leeway: DEFAULT_LEEWAY,
        })
    }

    /// Adds a public key under its `kid`.
    pub fn with_key(
        mut self,
        key_id: impl Into<String>,
        key: DecodingKey,
    ) -> Result<Self, JwtConfigError> {
        let key_id = key_id.into();
        if key.family() == AlgorithmFamily::Hmac {
            return Err(JwtConfigError::Symmetric);
        }
        if self.algorithms_for(&key).is_empty() {
            return Err(JwtConfigError::UnusableKey);
        }
        if self.keys.iter().any(|(existing, _)| *existing == key_id) {
            return Err(JwtConfigError::DuplicateKeyId);
        }
        self.keys.push((key_id, key));
        Ok(self)
    }

    /// Names the claim that lists the roles as strings. The default is `roles`.
    #[must_use]
    pub fn with_roles_claim(mut self, claim: impl Into<String>) -> Self {
        self.roles_claim = claim.into();
        self
    }

    /// Sets the tolerated clock difference. The default is 30 seconds.
    #[must_use]
    pub fn with_leeway(mut self, leeway: Duration) -> Self {
        self.leeway = leeway;
        self
    }

    fn algorithms_for(&self, key: &DecodingKey) -> Vec<Algorithm> {
        self.algorithms
            .iter()
            .copied()
            .filter(|algorithm| algorithm.family() == key.family())
            .collect()
    }

    /// The key named by `kid`. A token without one is accepted only when there
    /// is a single key.
    fn key(&self, key_id: Option<&str>) -> Option<&DecodingKey> {
        match (key_id, self.keys.as_slice()) {
            (Some(key_id), keys) => keys.iter().find(|(id, _)| id == key_id).map(|(_, key)| key),
            (None, [(_, key)]) => Some(key),
            (None, _) => None,
        }
    }

    fn verify(&self, token: &str) -> Result<Principal, AuthError> {
        let header = decode_header(token).map_err(|_| AuthError::Invalid)?;
        let key = self.key(header.kid.as_deref()).ok_or(AuthError::Invalid)?;

        let algorithms = self.algorithms_for(key);
        let first = *algorithms.first().ok_or(AuthError::Invalid)?;
        let mut validation = Validation::new(first);
        validation.algorithms = algorithms;
        validation.set_required_spec_claims(&["exp", "iss", "aud", "sub"]);
        validation.set_issuer(&[&self.issuer]);
        validation.set_audience(&[&self.audience]);
        validation.validate_nbf = true;
        validation.leeway = self.leeway.as_secs();

        let claims = decode::<Map<String, Value>>(token, key, &validation)
            .map_err(|error| match error.kind() {
                ErrorKind::ExpiredSignature => AuthError::Expired,
                _ => AuthError::Invalid,
            })?
            .claims;

        let subject = claims
            .get("sub")
            .and_then(Value::as_str)
            .ok_or(AuthError::Invalid)?;
        let expires_at = claims
            .get("exp")
            .and_then(Value::as_f64)
            .and_then(|seconds| Duration::try_from_secs_f64(seconds).ok())
            .and_then(|since_epoch| UNIX_EPOCH.checked_add(since_epoch))
            .and_then(|at| at.checked_add(self.leeway))
            .ok_or(AuthError::Invalid)?;

        let mut principal = Principal::new(subject).with_expiry(expires_at);
        if let Some(Value::Array(roles)) = claims.get(&self.roles_claim) {
            principal.roles = roles
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect();
        }
        Ok(principal)
    }
}

impl Authenticator for JwtAuthenticator {
    async fn authenticate(&self, token: &BearerToken) -> Result<Principal, AuthError> {
        self.verify(token.expose())
    }
}
