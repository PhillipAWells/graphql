# pawells-graphql-server

A GraphQL server on `async-graphql` and `axum` with secure defaults: authenticated queries, mutations and subscriptions, resource limits, and masked errors.

## Installation

The crate is published to the `pawells` registry. Declare it in `.cargo/config.toml`:

```toml
[registries.pawells]
index = "sparse+https://cargo-registry.pragma-once.net/"
```

```toml
[dependencies]
async-graphql = { version = "7.2.1", default-features = false }
pawells-graphql-server = { version = "4", registry = "pawells" }
```

## Usage

```rust,no_run
use async_graphql::{EmptyMutation, EmptySubscription, Object, Schema};
use pawells_graphql_server::{AuthError, Authenticator, BearerToken, GraphqlServer, Principal};

struct Tokens;

impl Authenticator for Tokens {
    async fn authenticate(&self, token: &BearerToken) -> Result<Principal, AuthError> {
        // Check the token against your identity provider here.
        let _ = token.expose();
        Err(AuthError::Invalid)
    }
}

struct Query;

#[Object]
impl Query {
    async fn hello(&self) -> &str {
        "world"
    }
}

#[tokio::main]
async fn main() -> std::io::Result<()> {
    let schema = Schema::build(Query, EmptyMutation, EmptySubscription);
    let (router, _schema) = GraphqlServer::builder(schema, Tokens).build();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:8000").await?;
    axum::serve(listener, router).await
}
```

Queries and mutations are `POST /graphql` with `content-type: application/json` and `Authorization: Bearer <token>`. Subscriptions use `graphql-transport-ws` on `/graphql/ws`, with `{"authorization": "Bearer <token>"}` as the `connection_init` payload.

A full example with subscriptions is in `examples/demo.rs`. `cargo run --example demo -- --sdl` prints its schema. Its fixed tokens are for tests only.

### Guards and errors

```rust,ignore
#[graphql(guard = "RequireRole::new(\"admin\")")]
async fn audit_log(&self) -> Vec<String> { /* ... */ }
```

Return `coded_error(ErrorCode::BadUserInput, "...")` for messages that clients may see. Every other resolver error, input validator errors included, reaches the client as `INTERNAL`. Observe the originals with `on_internal_error`.

### JWT

The `jwt` feature adds `jwt::JwtAuthenticator`. The application supplies the public keys; nothing is fetched.

The feature builds `aws-lc-sys`, which needs a C compiler. On Windows it also needs NASM, or the environment variable `AWS_LC_SYS_PREBUILT_NASM=1`.

```rust,ignore
let authenticator = JwtAuthenticator::new(issuer, audience, &[Algorithm::EdDSA])?
    .with_key("key-1", DecodingKey::from_ed_pem(public_key_pem)?)?;
```

Its backend, `aws-lc-rs`, needs a C compiler to build. Do not also enable `jsonwebtoken`'s `rust_crypto` feature: `jsonwebtoken` then cannot choose a backend and panics.

### Schema export

Print `export_sdl(&schema)` from your own program and commit the result for code generation.

## What is not covered

- Rate limiting, CORS and TLS termination: add them in front of or around the router.
- Revocation: a token is checked once per request and once per WebSocket. An open socket lasts until the token expires.
- Events across instances: `Topic` is in-process.

## License

MIT
