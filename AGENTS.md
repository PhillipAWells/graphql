# graphql

<!-- >>> baseline -->
## Shared rules

- Do not commit on `main` or `dev`, except the first commit of a new repository. Work in a worktree on a `feature/` or `fix/` branch off `dev`, or a `hotfix/` branch off `main`.
- Use merge commits only. Merge hotfixes into both `main` and `dev`. Remove merged branches and worktrees.
- Merge into `main` only a commit that passed CI. Contributors who are not code owners use pull requests.
- Use Conventional Commits. Add no AI attribution or contributor credits.
- Run `sh scripts/check.sh` and pass it before pushing.
- Never use `--no-verify`, force-push or `git add -A`.
- Create release or dev release tags only when asked.
- Do not hand-edit `CHANGELOG.md`, files listed in `baseline.lock` or text between baseline markers.
- Update `README.md`, `SPEC.md` and `AGENTS.md` in the same change as the code they describe.
- Keep `AGENTS.md` to direct instructions. Point to documents by path.
- Never commit secrets.
- Read `CHANGELOG.md` and `git log` when you need history.
- Read `SPEC.md`, if present, before changing public behaviour.
- Read `docs/CONVENTIONS.md` before releasing, publishing, adding a dependency, or changing licensing, badges or repository settings.

### Node

- Use TypeScript in strict mode, with ESM.
- Use Yarn Berry only.
- Support all Node LTS versions that are not end-of-life.
- Publish only through CI.

### Rust

- Use the latest stable Rust.
- Format with `rustfmt`.
- Treat Clippy warnings as errors.
- Publish nothing to crates.io.
<!-- <<< baseline -->

## Project

GraphQL client utilities, a Rust server, code generation and Nx tooling.

- Check: `sh scripts/check.sh`
- Layout: the Rust crate is `crates/graphql-server`, the npm packages are in `packages/`.
- End-to-end test only: `yarn workspace @pawells/graphql-common run test:e2e` (after `yarn build`; needs Cargo).

## Read on demand

- `README.md`: before changing installation or usage.
- `crates/graphql-server/SPEC.md`, `packages/*/SPEC.md`: before changing public behaviour.

## Repository rules

- One version: `[workspace.package] version` in `Cargo.toml` and `version` in each `packages/*/package.json`.
- The crate goes to the `pawells` registry (`.cargo/config.toml`). A published version is permanent. It must be listed in `sources.json` of `PhillipAWells/cargo-registry`.
- The crate keeps its own `LICENSE`, and nothing its build needs lies outside its directory. Exclude tests that read `testdata/` in its `Cargo.toml`.
- This repository is public: never name private projects, hosts (the registry URL excepted), email addresses or local paths in a tracked file.
- When the wire contract changes, change `testdata/vectors/protocol.json` and every package and crate that asserts it together.
- `testdata/schema.graphql` is the schema of the example server. Regenerate it with `cargo run -p pawells-graphql-server --example demo -- --sdl > testdata/schema.graphql`.
- Generated client code imports no `@pawells` package.
- `yarn build` must not need Cargo.
