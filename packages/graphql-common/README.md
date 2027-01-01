# @pawells/graphql-common

Apollo Client 4 factory, wire contract and Relay types for GraphQL clients.

[![License: MIT](https://img.shields.io/badge/License-MIT-yellow.svg)](./LICENSE)
[![Sponsor](https://img.shields.io/github/sponsors/PhillipAWells)](https://github.com/sponsors/PhillipAWells)

There is no stable release of 4.0.0 yet, only dev builds.

## Installation

Install the dev build. Without `@dev` you get an empty placeholder until the first release.

```bash
yarn add @pawells/graphql-common@dev @apollo/client graphql graphql-ws rxjs
```

The package is ESM-only and needs Node.js 22.18 or later. The exact contract is in [SPEC.md](./SPEC.md).

## Usage

```ts
import { gql } from '@apollo/client';
import { createGraphQLClient, hasErrorCode } from '@pawells/graphql-common';

const graphql = createGraphQLClient({
	httpUri: 'https://api.example.com/graphql',
	wsUri: 'wss://api.example.com/graphql/ws',
	getToken: () => sessionStorage.getItem('token'),
});

try {
	await graphql.client.query({ query: gql`query Me { me }` });
} catch (error) {
	if (hasErrorCode(error, 'UNAUTHENTICATED')) {
		// sign in again
	}
}

await graphql.reset(); // on logout
graphql.dispose(); // when done
```

Tokens are only sent over TLS, or to a loopback host. Cookies are never sent. The client logs nothing: pass `onError` to see failures.

A failed subscription arrives as `result.error`, as with any Apollo Client 4 subscription.

## License

[MIT](./LICENSE)
