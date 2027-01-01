# @pawells/react-graphql specification

## Exports

| Export | Meaning |
| --- | --- |
| `GraphQLProvider` | Props (`IGraphQLProviderProps`) `options`, `sessionKey?`, `fallback?`, `children?` |
| `useConnectionState()` | Current `GraphQLConnectionState` |
| `useGraphQLReconnect()` | Function that reconnects the socket |
| `useGraphQLReset()` | Function that clears the cache and reconnects |
| `createGraphQLClient`, `GraphQLConnectionState` | From `@pawells/graphql-common` |

`options` are those of `createGraphQLClient`.

## Behaviour

- A change of `httpUri`, `wsUri`, `cache` or `sessionKey` disposes the client and creates another. `fallback` shows in between and before the first client, so the children remount.
- A passed `cache` is reset when a provider uses it with a `sessionKey` other than the one it was last used with, also after a remount. Its first use does not reset it, and nothing is remembered across page loads. Providers that share a cache at the same time must pass the same `sessionKey`.
- A new `getToken` or `onError` does not replace the client; the newest is used. A new `defaultOptions` applies to the next client only.
- Invalid options throw while the client is created; an error boundary receives the error.
- The hooks throw `GraphQLClientError` with code `CONTEXT_NOT_FOUND` outside the provider.
