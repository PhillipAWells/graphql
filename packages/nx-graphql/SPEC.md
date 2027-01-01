# @pawells/nx-graphql specification

The package also exports the executors as functions: `buildSchemaExecutor` and `codegenExecutor`, with the types `IBuildSchemaOptions`, `ICodegenOptions` and `ProcessRunner`.

## build-schema

| Option | Meaning |
| --- | --- |
| `cargoPackage` | Cargo package |
| `bin` or `example` | Exactly one: the program that prints the SDL to standard output |
| `args?` | Arguments for the program |
| `features?` | Cargo features |
| `outputFile` | Schema file |
| `check?` | Write nothing; fail if the file is missing or differs |

Runs `cargo run --quiet --locked -p <cargoPackage> --bin|--example <name>` without a shell. Package and target names match `^[A-Za-z0-9_][A-Za-z0-9_-]*$`. The file is written only if the output parses as SDL, with LF line endings.

## codegen

| Option | Meaning |
| --- | --- |
| `schemaFile` | Existing SDL file |
| `documentsGlob` | Operation files |
| `outputFile` | `.ts` file to write |
| `preset` | `node` (`graphql-codegen-ts`) or `react` (`graphql-codegen-react`), each after `typescript-operations` and `typed-document-node` |
| `config?` | Codegen config. Defaults: `useTypeImports`, `documentNodeImport: '@apollo/client#TypedDocumentNode'`. `namingConvention` is always `keep` |

The output starts with `/* eslint-disable */`.

## Paths

A path is rejected if it is absolute, has a `..` segment, or leaves the workspace through a link, including a link above a file that does not exist yet. A glob may not be negated, be a URL or start a group with a root; its literal leading part is checked like a path. Files that the glob itself reaches through links are read.

A failed executor returns `success: false` and prints the reason.
