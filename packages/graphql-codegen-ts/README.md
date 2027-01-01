# @pawells/graphql-codegen-ts

GraphQL Code Generator plugin that generates a typed Apollo Client 4 wrapper class.

[![License: MIT](https://img.shields.io/badge/License-MIT-yellow.svg)](./LICENSE)
[![Sponsor](https://img.shields.io/github/sponsors/PhillipAWells)](https://github.com/sponsors/PhillipAWells)

There is no stable release of 4.0.0 yet, only dev builds.

## Installation

Install the dev build. Without `@dev` you get an empty placeholder until the first release.

```bash
yarn add @apollo/client graphql
yarn add --dev @pawells/graphql-codegen-ts@dev @graphql-codegen/cli @graphql-codegen/typescript-operations @graphql-codegen/typed-document-node
```

The package is ESM-only and needs Node.js 22.18 or later. The exact contract is in [SPEC.md](./SPEC.md).

## Usage

```ts
// codegen.ts
export default {
	schema: 'schema.graphql',
	documents: 'src/**/*.graphql',
	generates: {
		'src/generated/graphql.ts': {
			plugins: ['typescript-operations', 'typed-document-node', '@pawells/graphql-codegen-ts'],
		},
	},
	config: { namingConvention: 'keep', useTypeImports: true, documentNodeImport: '@apollo/client#TypedDocumentNode' },
};
```

```ts
const api = new ApolloWrapper(client);
const { data } = await api.queries.GetUser({ id: '1' });
await api.mutations.Rename({ name: 'Ada' });
api.subscriptions.UserChanged().subscribe(({ data, error }) => {});
```

The generated code imports only from `@apollo/client`, so this package is a development dependency.

## License

[MIT](./LICENSE)
