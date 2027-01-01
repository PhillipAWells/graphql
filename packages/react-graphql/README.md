# @pawells/react-graphql

React provider and hooks for an Apollo Client 4 GraphQL connection.

[![License: MIT](https://img.shields.io/badge/License-MIT-yellow.svg)](./LICENSE)
[![Sponsor](https://img.shields.io/github/sponsors/PhillipAWells)](https://github.com/sponsors/PhillipAWells)

There is no stable release of 4.0.0 yet, only dev builds.

## Installation

Install the dev build. Without `@dev` you get an empty placeholder until the first release.

```bash
yarn add @pawells/react-graphql@dev @apollo/client graphql graphql-ws rxjs react react-dom
```

The package is ESM-only and needs Node.js 22.18 or later. The exact contract is in [SPEC.md](./SPEC.md).

## Usage

```tsx
import { GraphQLProvider, useConnectionState } from '@pawells/react-graphql';

function Status() {
	return <p>{useConnectionState()}</p>;
}

export function Root({ userId }: { userId: string }) {
	return (
		<GraphQLProvider
			options={{
				httpUri: 'https://api.example.com/graphql',
				wsUri: 'wss://api.example.com/graphql/ws',
				getToken: () => sessionStorage.getItem('token'),
			}}
			sessionKey={userId}
		>
			<Status />
		</GraphQLProvider>
	);
}
```

Apollo's hooks (`useQuery` and others) work inside the provider. Change `sessionKey` when the signed-in user changes, so that no data of the previous user remains.

## License

[MIT](./LICENSE)
