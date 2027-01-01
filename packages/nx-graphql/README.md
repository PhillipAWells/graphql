# @pawells/nx-graphql

Nx executors that export a GraphQL schema from a Rust server and run GraphQL Code Generator.

[![License: MIT](https://img.shields.io/badge/License-MIT-yellow.svg)](./LICENSE)
[![Sponsor](https://img.shields.io/github/sponsors/PhillipAWells)](https://github.com/sponsors/PhillipAWells)

Version 4.0.0 is not released yet.

## Installation

Once released:

```bash
yarn add @apollo/client graphql react
yarn add --dev @pawells/nx-graphql @graphql-codegen/cli @graphql-codegen/typescript-operations @graphql-codegen/typed-document-node @pawells/graphql-codegen-ts @pawells/graphql-codegen-react nx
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
