//! `JwtAuthenticator`. Keys are generated for each run.

#![cfg(feature = "jwt")]

use std::time::{Duration, UNIX_EPOCH};

use aws_lc_rs::signature::{
    ECDSA_P256_SHA256_FIXED_SIGNING, EcdsaKeyPair, Ed25519KeyPair, KeyPair,
};
use jsonwebtoken::{EncodingKey, Header, encode, get_current_timestamp};
use pawells_graphql_server::{
    AuthError, Authenticator, BearerToken, Principal,
    jwt::{Algorithm, DecodingKey, JwtAuthenticator, JwtConfigError},
};
use serde_json::{Value, json};

const ISSUER: &str = "https://issuer.test";
const AUDIENCE: &str = "api";

struct Signer {
    private: EncodingKey,
    public: DecodingKey,
    /// The public key as a JWK carries it.
    x: String,
}

fn signer() -> Signer {
    let pair = Ed25519KeyPair::generate().unwrap();
    Signer {
        private: EncodingKey::from_ed_der(pair.to_pkcs8v1().unwrap().as_ref()),
        public: DecodingKey::from_ed_der(pair.public_key().as_ref()),
        x: base64url(pair.public_key().as_ref()),
    }
}

/// Base64url without padding.
fn base64url(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut text = String::new();
    for chunk in bytes.chunks(3) {
        let mut block = [0; 4];
        block[1..=chunk.len()].copy_from_slice(chunk);
        let bits = u32::from_be_bytes(block);
        for index in 0..=chunk.len() {
            text.push(char::from(
                ALPHABET[(bits >> (18 - 6 * index)) as usize & 63],
            ));
        }
    }
    text
}

fn authenticator(signer: &Signer) -> JwtAuthenticator {
    JwtAuthenticator::new(ISSUER, AUDIENCE, &[Algorithm::EdDSA])
        .unwrap()
        .with_key("one", signer.public.clone())
        .unwrap()
}

fn claims() -> Value {
    json!({
        "sub": "alice",
        "iss": ISSUER,
        "aud": AUDIENCE,
        "exp": get_current_timestamp() + 600,
        "roles": ["admin"],
    })
}

fn sign(key: &EncodingKey, algorithm: Algorithm, key_id: Option<&str>, claims: &Value) -> String {
    let mut header = Header::new(algorithm);
    header.kid = key_id.map(str::to_owned);
    encode(&header, claims, key).unwrap()
}

fn token(signer: &Signer, claims: &Value) -> String {
    sign(&signer.private, Algorithm::EdDSA, Some("one"), claims)
}

async fn check(authenticator: &JwtAuthenticator, token: &str) -> Result<Principal, AuthError> {
    authenticator.authenticate(&BearerToken::new(token)).await
}

#[tokio::test]
async fn a_valid_token_gives_the_principal() {
    let signer = signer();
    let claims = claims();
    let authenticator = authenticator(&signer).with_leeway(Duration::ZERO);

    let principal = check(&authenticator, &token(&signer, &claims))
        .await
        .unwrap();
    assert_eq!(principal.subject, "alice");
    assert_eq!(principal.roles, ["admin"]);
    let exp = claims["exp"].as_u64().unwrap();
    assert_eq!(
        principal.expires_at,
        Some(UNIX_EPOCH + Duration::from_secs(exp))
    );
}

#[tokio::test]
async fn the_roles_claim_name_is_configurable() {
    let signer = signer();
    let mut claims = claims();
    claims["groups"] = json!(["writer"]);
    let authenticator = authenticator(&signer).with_roles_claim("groups");

    let principal = check(&authenticator, &token(&signer, &claims))
        .await
        .unwrap();
    assert_eq!(principal.roles, ["writer"]);
}

#[tokio::test]
async fn the_key_is_chosen_by_its_id() {
    let (first, second) = (signer(), signer());
    let authenticator = authenticator(&first)
        .with_key("two", second.public.clone())
        .unwrap();
    let signed = |key: &Signer, key_id| sign(&key.private, Algorithm::EdDSA, key_id, &claims());

    assert!(
        check(&authenticator, &signed(&first, Some("one")))
            .await
            .is_ok()
    );
    assert!(
        check(&authenticator, &signed(&second, Some("two")))
            .await
            .is_ok()
    );
    for refused in [
        signed(&second, Some("one")),
        signed(&first, Some("three")),
        signed(&first, None),
    ] {
        assert_eq!(
            check(&authenticator, &refused).await,
            Err(AuthError::Invalid)
        );
    }
}

#[tokio::test]
async fn required_claims_are_enforced() {
    let signer = signer();
    let authenticator = authenticator(&signer);
    let changes: [(&str, Option<Value>); 12] = [
        ("exp", None),
        ("iss", None),
        ("aud", None),
        ("sub", None),
        ("iss", Some(json!("https://other.test"))),
        ("aud", Some(json!("other"))),
        ("sub", Some(json!(1))),
        ("exp", Some(json!("tomorrow"))),
        ("nbf", Some(json!(get_current_timestamp() + 600))),
        ("nbf", Some(json!("tomorrow"))),
        ("iss", Some(json!(1))),
        ("aud", Some(json!(1))),
    ];
    for (claim, value) in changes {
        let mut claims = claims();
        match &value {
            Some(value) => claims[claim] = value.clone(),
            None => {
                claims.as_object_mut().unwrap().remove(claim);
            }
        }
        assert_eq!(
            check(&authenticator, &token(&signer, &claims)).await,
            Err(AuthError::Invalid),
            "{claim}: {value:?}"
        );
    }
}

#[tokio::test]
async fn an_expired_token_is_refused() {
    let signer = signer();
    let mut claims = claims();
    claims["exp"] = json!(get_current_timestamp() - 600);
    assert_eq!(
        check(&authenticator(&signer), &token(&signer, &claims)).await,
        Err(AuthError::Expired)
    );
}

#[tokio::test]
async fn other_algorithms_and_unsigned_tokens_are_refused() {
    let signer = signer();
    let authenticator = authenticator(&signer);

    let secret = EncodingKey::from_secret(b"not a secret, only a test value").unwrap();
    let hmac = sign(&secret, Algorithm::HS256, Some("one"), &claims());

    let rng = aws_lc_rs::rand::SystemRandom::new();
    let pkcs8 = EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, &rng).unwrap();
    let ecdsa = sign(
        &EncodingKey::from_ec_der(pkcs8.as_ref()),
        Algorithm::ES256,
        Some("one"),
        &claims(),
    );

    // {"alg":"none"} . {"sub":"alice"} . (no signature)
    let unsigned = format!("{}.{}.", "eyJhbGciOiJub25lIn0", "eyJzdWIiOiJhbGljZSJ9");

    for refused in [hmac, ecdsa, unsigned, "not-a-token".to_owned()] {
        assert_eq!(
            check(&authenticator, &refused).await,
            Err(AuthError::Invalid),
            "{refused}"
        );
    }
}

/// Only the application supplies keys: one named or carried by the token is not used.
#[tokio::test]
async fn keys_offered_by_a_token_are_not_used() {
    let (ours, theirs) = (signer(), signer());
    let mut header = Header::new(Algorithm::EdDSA);
    header.kid = Some("one".to_owned());
    header.jku = Some("https://attacker.test/keys".to_owned());
    header.jwk = serde_json::from_value(json!({
        "kty": "OKP",
        "crv": "Ed25519",
        "x": theirs.x,
    }))
    .unwrap();
    let forged = encode(&header, &claims(), &theirs.private).unwrap();

    assert_eq!(
        check(&authenticator(&ours), &forged).await,
        Err(AuthError::Invalid)
    );
}

#[test]
fn unsafe_configurations_are_refused() {
    let new = |algorithms: &[Algorithm]| JwtAuthenticator::new(ISSUER, AUDIENCE, algorithms);

    assert_eq!(new(&[]).unwrap_err(), JwtConfigError::NoAlgorithm);
    assert_eq!(
        new(&[Algorithm::EdDSA, Algorithm::HS256]).unwrap_err(),
        JwtConfigError::Symmetric
    );
    let secret = DecodingKey::from_secret(b"test value").unwrap();
    assert_eq!(
        new(&[Algorithm::EdDSA])
            .unwrap()
            .with_key("a", secret)
            .unwrap_err(),
        JwtConfigError::Symmetric
    );
    assert_eq!(
        new(&[Algorithm::ES256])
            .unwrap()
            .with_key("a", signer().public)
            .unwrap_err(),
        JwtConfigError::UnusableKey
    );
    assert_eq!(
        authenticator(&signer())
            .with_key("one", signer().public)
            .unwrap_err(),
        JwtConfigError::DuplicateKeyId
    );
}
