# @pawells/graphql-codegen-ts

GraphQL Code Generator plugin that generates a typed Apollo Client 4 wrapper class.

[![License: MIT](https://img.shields.io/badge/License-MIT-yellow.svg)](./LICENSE)
[![Sponsor](https://img.shields.io/github/sponsors/PhillipAWells)](https://github.com/sponsors/PhillipAWells)

Version 4.0.0 is not released yet.

## Installation

Once released:

```bash
yarn add @apollo/client graphql
yarn add --dev @pawells/graphql-codegen-ts @graphql-codegen/cli @graphql-codegen/typescript-operations @graphql-codegen/typed-document-node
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
