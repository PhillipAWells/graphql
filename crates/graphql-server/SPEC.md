# pawells-graphql-server specification

The wire contract shared with the TypeScript packages is in `testdata/vectors/protocol.json` of the repository.

## API

| Item | Behaviour |
| --- | --- |
| `GraphqlServer::builder(SchemaBuilder, authenticator)` | Returns `GraphqlServerBuilder`: `.limits()`, `.allow_anonymous()`, `.introspection()`, `.on_internal_error()`, `.build() -> (axum::Router, Schema)` |
| `Authenticator` | `authenticate(&BearerToken) -> impl Future<Output = Result<Principal, AuthError>> + Send` |
| `Principal` | `subject`, `roles`, `expires_at`; `new`, `with_role`, `with_expiry`, `has_role` |
| `BearerToken` | `new`, `expose`; `Debug` is redacted |
| `AuthError` | `Missing`, `Invalid`, `Expired`, `Unavailable`; messages never hold the token |
| `RequireAuth`, `RequireRole` | Field guards: `UNAUTHENTICATED` without a principal, `FORBIDDEN` without the role |
| `ErrorCode`, `coded_error` | `extensions.code` values; `ErrorCode::ALL` lists them |
| `Limits`, `HTTP_PATH`, `WS_PATH` | See below |
| `Topic<T>` | `new(capacity)`, `publish`, `subscribe`; a lagging subscriber gets an `INTERNAL` error and its stream ends |
| `export_sdl(&Schema)` | Sorted SDL ending in one line feed |
| `jwt::JwtAuthenticator` | Feature `jwt`: `new(issuer, audience, algorithms)`, `.with_key(id, key)`, `.with_roles_claim()`, `.with_leeway()` |
| `jwt::JwtConfigError` | Error of `new` and `with_key` |
| `jwt::Algorithm`, `jwt::DecodingKey` | Re-exported from `jsonwebtoken` |

The returned `Schema` has the limits, the execution timeout and error masking; it must be executed inside a Tokio runtime. It does not authenticate.

## Authentication

Required on both transports unless `allow_anonymous(true)`. A token that is present and not accepted, or a principal that has already expired, is always refused.

## HTTP

- `POST /graphql` only. Other methods get 405.
- One `Authorization: Bearer <token>` header; cookies are not read. Refusal is 401 with `UNAUTHENTICATED`.
- `content-type: application/json` only (415). A batch or an unreadable request gets 400, a body over the limit 413.
- GraphQL errors, including `TIMEOUT`, are sent with status 200.

## WebSocket

`GET /graphql/ws` with the subprotocol `graphql-transport-ws`; otherwise 400. When `max_connections` or `max_unacknowledged_connections` is full, a new socket takes the place of the oldest one that is not acknowledged, which is closed with 4408. With no such socket to close: 503. A socket is evicted or acknowledged, never both; an evicted one may take a moment to close.

| Event | Close code |
| --- | --- |
| Token refused, an invalid message, or an operation ID over `max_operation_id_bytes` | 1002 |
| Message too large or a transport error | 1009 |
| `subscribe` before `connection_ack` | 1011 |
| Nothing received within the idle timeout | 3008 |
| Principal expired | 4402 |
| Not acknowledged within the init timeout, pings or not, or evicted before that | 4408 |
| ID already in use | 4409 |
| Second `connection_init` | 4429 |

A `subscribe` over the per-connection limit gets an `error` message with `TOO_MANY_SUBSCRIPTIONS`; the connection stays open.

A client is read only as fast as its operations are taken over, so messages do not queue up in the server.

The execution timeout applies to each execution and subscription item, not to a subscription resolver that sets up its stream.

## Errors

Parse, validation and limit errors carry no code. At most `max_errors` of them are sent, each message cut to `max_error_message_bytes`. The reason of a close frame is cut to 123 bytes. An execution error without `extensions.code` becomes `INTERNAL` with the message `internal server error`.

## Limits

| Field | Default |
| --- | --- |
| `max_depth` | 12 (at least 16 while introspection is on) |
| `max_complexity` | 1000 |
| `max_directives` | 8 per field |
| `max_recursion` | 32 |
| `max_nesting` | 64 brackets of any kind in the query text, strings and comments apart |
| `max_selections` | 10000 fields, spreads, inline fragments, directives and variable uses |
| `max_arguments` | 64 per field or directive |
| `max_input_bytes` | 4194304 bytes of argument values |
| `max_variables` | 100 per operation |
| `max_operations` | 10 per document |
| `max_fragments` | 128 per document |
| `max_name_length` | 256 |
| `max_errors` | 50 errors of a refused document |
| `max_error_message_bytes` | 1024 |
| `max_body_bytes`, `max_message_bytes` | 131072 |
| `request_timeout` | 30 s |
| `max_subscriptions_per_connection` | 32 |
| `max_operation_id_bytes` | 128 |
| `max_connections` | 1024 |
| `max_unacknowledged_connections` | 128 |
| `init_timeout` | 10 s |
| `idle_timeout` | 60 s |

### Document checks

Made before `async-graphql` validates or measures a document, on both transports and on the returned `Schema`. Only the checks of brackets and block strings come before the parser: the others need the parsed document. A refusal is one error without `extensions.code`. A refused document reaches neither the parsing and validation hooks of other extensions nor `on_internal_error`.

- Brackets nested past `max_nesting`, and unterminated block strings, are refused before parsing.
- `max_selections` and `max_input_bytes` are sums over every operation and fragment definition, each with its fragments expanded. A value is counted once for each use in the document, not for each item of a list a resolver returns: about 16 bytes per value, plus the text of strings, names and numbers. A variable counts as the request value or the largest default.
- Fragment cycles, repeated argument names, variables of unknown types and, at the first one, conflicting fields are refused.
- A subscription operation must select exactly one root field, counted through fragments. `async-graphql` starts a stream only for a field written directly in the operation.

List fields must declare a `complexity` that uses their page size, and cap it.

## Introspection

Introspection and field suggestions are off by default. There is no GraphiQL or Playground.

## JWT

- Asymmetric algorithms from an explicit allowlist; HMAC and `none` are refused.
- Keys are chosen by `kid`; a token without `kid` is accepted only when there is one key.
- `exp`, `iss`, `aud` and `sub` are required; `nbf` is checked when present.
- Leeway is 30 s by default. `Principal.expires_at` is `exp` plus the leeway.
- Roles are the strings of the array claim `roles` (configurable).
