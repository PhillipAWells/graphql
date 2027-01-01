# pawells-graphql-server

A GraphQL server on `async-graphql` and `axum` with secure defaults: authenticated queries, mutations and subscriptions, per-request resource limits, and masked errors.

## Installation

Version 4.0.0 is not released yet. Once released, it is in the `pawells` registry. Declare that in `.cargo/config.toml`:

```toml
[registries.pawells]
index = "sparse+https://cargo-registry.pragma-once.net/"
```

```toml
[dependencies]
async-graphql = { version = "7.2.1", default-features = false }
axum = "0.8"
pawells-graphql-server = { version = "4", registry = "pawells" }
tokio = { version = "1", features = ["macros", "net", "rt-multi-thread"] }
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

The `jwt` feature (`features = ["jwt"]` on the dependency) adds `jwt::JwtAuthenticator`. The application supplies the public keys; nothing is fetched.

The feature builds `aws-lc-sys`, which needs a C compiler. On Windows it also needs NASM, or the environment variable `AWS_LC_SYS_PREBUILT_NASM=1`.

```rust,ignore
let authenticator = JwtAuthenticator::new(issuer, audience, &[Algorithm::EdDSA])?
    .with_key("key-1", DecodingKey::from_ed_pem(public_key_pem)?)?;
```

Do not also enable `jsonwebtoken`'s `rust_crypto` feature: `jsonwebtoken` then cannot choose a backend and panics.

### Schema export

Print `export_sdl(&schema)` from your own program and commit the result for code generation.

## Limits

`Limits` is on by default and set with `.limits()`; `SPEC.md` lists every field and default.

```rust,ignore
let mut limits = Limits::default();
limits.max_selections = 20_000;
let builder = GraphqlServer::builder(schema, Tokens).limits(limits);
```

Before `async-graphql` validates a document, the server bounds its bracket nesting, its size with fragments expanded, the size of argument values counted once for each use in the document, and the number of operations, fragments, variables and arguments. The errors of a refused document are capped in number and length. A subscription must select exactly one root field; write that field directly in the operation, because `async-graphql` starts no stream for a root field selected through a fragment.

A large legitimate document or input can meet these limits: raise `max_selections` or `max_input_bytes` then.

## What is not covered

The limits bound what one request or socket can cost. They do not make a public server safe on their own.

- Rate limiting, CORS and TLS termination: add them in front of or around the router.
- Load: HTTP requests in flight are not counted, and there is no limit per client or address. One client can take every WebSocket slot with a valid token. A new socket evicts the oldest one that is not acknowledged, so silent sockets do not keep others out, but a client that opens them fast enough can evict others before they are acknowledged.
- Frequency: a WebSocket can send one operation after another without pause, and each costs what the limits allow.
- HTTP connections: limits on their number and timeouts for reading headers belong to the proxy or the listener. `request_timeout` starts when the headers have been read.
- CPU: parsing and validation are synchronous, so `request_timeout` cannot stop them; the limits only keep them small. The timeout cannot stop a resolver that blocks either.
- Resolvers: their cost and the size of what they return. The budgets count what is written in the document, not each item of a list that a resolver returns. Declare `complexity` on list fields and cap page sizes; `__typename` costs no complexity.
- Parsing: only the message size, bracket nesting and unterminated block strings are checked before the parser of the library runs.
- Documents that these checks refuse do not reach the parsing and validation hooks of your own extensions, or `on_internal_error`: you cannot count or log those refusals there.
- Errors of execution are not capped.
- Revocation: a token is checked once per request and once per WebSocket. An open socket lasts until the token expires.
- Events across instances: `Topic` is in-process.

## License

MIT
