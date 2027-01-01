# @pawells/graphql-common specification

## Exports

| Export | Meaning |
| --- | --- |
| `createGraphQLClient(options)` | Returns `{ client, getConnectionState, subscribeConnectionState, restartConnection, reset, dispose }` |
| `GraphQLConnectionState` | `Idle`, `Connecting`, `Connected`, `Reconnecting`, `Disconnected`, `Error` |
| `GraphQLClientError` | `Error` with a stable `code` |
| `GRAPHQL_ERROR_CODES`, `WS_CLOSE_CODES` | Wire contract values |
| `hasErrorCode(error, code)` | Reads GraphQL errors, the body of a failed HTTP response and `GraphQLClientError.code` |
| `IConnection<T>`, `IEdge<T>`, `IPageInfo`, `connectionNodes` | Relay connections, camelCase fields |

Exported types: `IGraphQLClient`, `IGraphQLClientOptions`, `TokenProvider`, `GraphQLErrorCode`.

Options: `httpUri`, `wsUri?`, `getToken?`, `cache?`, `defaultOptions?`, `onError?`.

## Behaviour

- URIs: `https`/`wss` anywhere; `http`/`ws` only for `localhost`, `127.0.0.0/8` and `[::1]`; no user info. Otherwise the factory throws `INVALID_URI` or `INSECURE_URI`.
- `getToken` is called for every HTTP request and every socket connection. If it throws, the operation fails with `TOKEN_UNAVAILABLE` and is not retried.
- HTTP requests omit credentials.
- Queries are attempted up to 3 times on a network failure, 429 or 5xx. Mutations are never retried.
- The socket opens with the first subscription. State is `Idle` until then and after the last subscription ends.
- A lost socket is retried up to 5 times with growing delays. Close 4402 (token expired) reconnects with a new token. Closes 1002 (token rejected), 1011, 4409 and 4429 are not retried.
- State becomes `Error` when a subscription fails for another reason than a GraphQL error. It stays `Error` when the socket then closes, until a subscription starts or `restartConnection()` is called.
- `restartConnection()` reconnects at once if a subscription is active. It cannot revive a subscription that already failed.
- `reset()` clears the store without refetching, then restarts the socket.
- `dispose()` completes subscriptions, fails running queries and mutations with `DISPOSED`, and leaves no timer or socket. Later operations fail with `DISPOSED`.
- Without `wsUri`, a subscription fails with `SUBSCRIPTIONS_NOT_CONFIGURED`.

## Wire contract

`testdata/vectors/protocol.json` in the repository holds the paths, subprotocol, error codes, close codes, timings and message size limit. A test compares this package with it.
