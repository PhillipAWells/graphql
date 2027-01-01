# graphql

GraphQL client utilities, a Rust server, code generation and Nx tooling.

[![CI](https://github.com/PhillipAWells/graphql/actions/workflows/ci.yml/badge.svg?branch=dev)](https://github.com/PhillipAWells/graphql/actions/workflows/ci.yml)
[![Release](https://github.com/PhillipAWells/graphql/actions/workflows/release.yml/badge.svg?event=push)](https://github.com/PhillipAWells/graphql/actions/workflows/release.yml)
[![License: MIT](https://img.shields.io/badge/License-MIT-yellow.svg)](./LICENSE)
[![Sponsor](https://img.shields.io/github/sponsors/PhillipAWells)](https://github.com/sponsors/PhillipAWells)

Not released yet. The first builds of version 4.0.0 will be dev builds.

## Packages

| Package | Purpose |
| --- | --- |
| [`@pawells/graphql-common`](./packages/graphql-common) | Apollo Client 4 factory, wire contract, Relay types |
| [`@pawells/graphql-codegen-ts`](./packages/graphql-codegen-ts) | Codegen plugin: typed client wrapper |
| [`@pawells/graphql-codegen-react`](./packages/graphql-codegen-react) | Codegen plugin: typed React hooks |
| [`@pawells/react-graphql`](./packages/react-graphql) | React provider and hooks |
| [`@pawells/nx-graphql`](./packages/nx-graphql) | Nx executors for schema export and code generation |

The server is a Rust crate:

| Crate | Purpose |
| --- | --- |
| [`pawells-graphql-server`](./crates/graphql-server) | GraphQL server with authentication, limits and subscriptions |

## Installation

Once released, install the packages you need, for example:

```bash
yarn add @pawells/react-graphql @apollo/client graphql graphql-ws rxjs react react-dom
```

The crate will be in the `pawells` Cargo registry; its [README](./crates/graphql-server/README.md) shows how to depend on it.

## Usage

Each package and crate README shows its use. To develop here, run:

```bash
sh scripts/check.sh
```

This needs Node, Yarn and a stable Rust toolchain with a C compiler.

## License

[MIT](./LICENSE)
