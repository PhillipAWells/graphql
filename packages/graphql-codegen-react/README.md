# @pawells/graphql-codegen-react

GraphQL Code Generator plugin that generates typed Apollo Client 4 React hooks.

[![License: MIT](https://img.shields.io/badge/License-MIT-yellow.svg)](./LICENSE)
[![Sponsor](https://img.shields.io/github/sponsors/PhillipAWells)](https://github.com/sponsors/PhillipAWells)

Version 4.0.0 is not released yet.

## Installation

Once released:

```bash
yarn add @apollo/client graphql react
yarn add --dev @pawells/graphql-codegen-react @graphql-codegen/cli @graphql-codegen/typescript-operations @graphql-codegen/typed-document-node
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
			plugins: ['typescript-operations', 'typed-document-node', '@pawells/graphql-codegen-react'],
		},
	},
	config: { namingConvention: 'keep', useTypeImports: true, documentNodeImport: '@apollo/client#TypedDocumentNode' },
};
```

```tsx
const { data } = useGetUserQuery({ variables: { id: '1' } });
const [rename] = useRenameMutation();
const changed = useUserChangedSubscription();
```

For the client itself use Apollo's `useApolloClient`. The plugin is a development dependency.

## License

[MIT](./LICENSE)
