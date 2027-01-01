# @pawells/nx-graphql

Nx executors that export a GraphQL schema from a Rust server and run GraphQL Code Generator.

[![License: MIT](https://img.shields.io/badge/License-MIT-yellow.svg)](./LICENSE)
[![Sponsor](https://img.shields.io/github/sponsors/PhillipAWells)](https://github.com/sponsors/PhillipAWells)

There is no stable release of 4.0.0 yet, only dev builds.

## Installation

Install the dev build. Without `@dev` you get an empty placeholder until the first release.

```bash
yarn add @apollo/client graphql react
yarn add --dev @pawells/nx-graphql@dev @graphql-codegen/cli @graphql-codegen/typescript-operations @graphql-codegen/typed-document-node @pawells/graphql-codegen-ts@dev @pawells/graphql-codegen-react@dev nx
```

The package is ESM-only and needs Node.js 22.18 or later. The exact contract is in [SPEC.md](./SPEC.md).

## Usage

```json
{
	"targets": {
		"schema": {
			"executor": "@pawells/nx-graphql:build-schema",
			"options": { "cargoPackage": "my-server", "bin": "my-server", "args": ["--sdl"], "outputFile": "schema.graphql" }
		},
		"codegen": {
			"executor": "@pawells/nx-graphql:codegen",
			"options": {
				"schemaFile": "schema.graphql",
				"documentsGlob": "apps/web/src/**/*.graphql",
				"outputFile": "apps/web/src/generated/graphql.ts",
				"preset": "react"
			}
		}
	}
}
```

`build-schema` runs `cargo run`, so it builds and executes your project code. All paths are relative to the workspace root and must stay inside it.

## License

[MIT](./LICENSE)
