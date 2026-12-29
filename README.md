# graphql

GraphQL utilities, code generation and Nx tooling.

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

A Rust server crate, `pawells-graphql-server`, is planned and not yet in this repository.

## Installation

Once released, install the packages you need, for example:

```bash
yarn add @pawells/react-graphql @apollo/client graphql graphql-ws rxjs react react-dom
```

## Usage

Each package README shows its use. To develop here, run:

```bash
sh scripts/check.sh
```

## License

[MIT](./LICENSE)
