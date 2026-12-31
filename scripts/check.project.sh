#!/bin/sh
# Project checks, run by scripts/check.sh after check.node.sh (which builds the
# packages) and check.rust.sh (which covers all features). Stops at the first failure.
set -eu

cd "$(dirname "$0")/.."

# The crate must build and pass without its features too.
cargo test --locked -p pawells-graphql-server --no-default-features
cargo clippy --locked -p pawells-graphql-server --all-targets --no-default-features -- -D warnings
RUSTDOCFLAGS='-D warnings' cargo doc --locked -p pawells-graphql-server --no-deps --all-features

# The TypeScript client against the example server.
yarn workspace @pawells/graphql-common run test:e2e
