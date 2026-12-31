# pawells-graphql-server specification

The wire contract shared with the TypeScript packages is in `testdata/vectors/protocol.json` of the repository.

## API

| Item | Behaviour |
| --- | --- |
| `GraphqlServer::builder(SchemaBuilder, authenticator)` | `.limits()`, `.allow_anonymous()`, `.introspection()`, `.on_internal_error()`, `.build() -> (axum::Router, Schema)` |
| `Authenticator` | `authenticate(&BearerToken) -> impl Future<Output = Result<Principal, AuthError>> + Send` |
| `Principal` | `subject`, `roles`, `expires_at`; `new`, `with_role`, `with_expiry`, `has_role` |
| `BearerToken` | `new`, `expose`; `Debug` is redacted |
| `AuthError` | `Missing`, `Invalid`, `Expired`, `Unavailable`; messages never hold the token |
| `RequireAuth`, `RequireRole` | Field guards: `UNAUTHENTICATED` without a principal, `FORBIDDEN` without the role |
| `ErrorCode`, `coded_error` | `extensions.code` values |
| `Limits`, `HTTP_PATH`, `WS_PATH` | See below |
| `Topic<T>` | `new(capacity)`, `publish`, `subscribe`; a lagging subscriber gets an `INTERNAL` error and its stream ends |
| `export_sdl(&Schema)` | Sorted SDL ending in one line feed |
| `jwt::JwtAuthenticator` | Feature `jwt` |

The returned `Schema` has the limits, the execution timeout and error masking; it must be executed inside a Tokio runtime. It does not authenticate.

## Authentication

Required on both transports unless `allow_anonymous(true)`. A token that is present and not accepted, or a principal that has already expired, is always refused.

## HTTP

- `POST /graphql` only. Other methods get 405.
- One `Authorization: Bearer <token>` header; cookies are not read. Refusal is 401 with `UNAUTHENTICATED`.
- `content-type: application/json` only (415). A batch or an unreadable request gets 400, a body over the limit 413.
- GraphQL errors, including `TIMEOUT`, are sent with status 200.

## WebSocket

`GET /graphql/ws` with the subprotocol `graphql-transport-ws`; otherwise 400. Over the connection limit: 503.

| Event | Close code |
| --- | --- |
| Token refused, or an invalid message | 1002 |
| Message too large or a transport error | 1009 |
| `subscribe` before `connection_ack` | 1011 |
| Nothing received within the idle timeout | 3008 |
| Principal expired | 4402 |
| Not acknowledged within the init timeout, pings or not | 4408 |
| ID already in use | 4409 |
| Second `connection_init` | 4429 |

A `subscribe` over the per-connection limit gets an `error` message with `TOO_MANY_SUBSCRIPTIONS`; the connection stays open.

A client is read only as fast as its operations are taken over, so messages do not queue up in the server.

The execution timeout applies to each execution and subscription item, not to a subscription resolver that sets up its stream.

## Errors

Parse, validation and limit errors are unchanged. An execution error without `extensions.code` becomes `INTERNAL` with the message `internal server error`.

## Limits

| Field | Default |
| --- | --- |
| `max_depth` | 12 (at least 16 while introspection is on) |
| `max_complexity` | 1000 |
| `max_directives` | 8 per field |
| `max_recursion` | 32 |
| `max_body_bytes`, `max_message_bytes` | 131072 |
| `request_timeout` | 30 s |
| `max_subscriptions_per_connection` | 32 |
| `max_connections` | 1024 |
| `init_timeout` | 10 s |
| `idle_timeout` | 60 s |

List fields must declare a `complexity` that uses their page size, and cap it.

## Introspection

Introspection and field suggestions are off by default. There is no GraphiQL or Playground.

## JWT

- Asymmetric algorithms from an explicit allowlist; HMAC and `none` are refused.
- Keys are chosen by `kid`; a token without `kid` is accepted only when there is one key.
- `exp`, `iss`, `aud` and `sub` are required; `nbf` is checked when present.
- Leeway is 30 s by default. `Principal.expires_at` is `exp` plus the leeway.
- Roles are the strings of the array claim `roles` (configurable).
