//! The committed schema is the schema of the example server.

#[allow(dead_code)]
#[path = "../examples/demo.rs"]
mod demo;

use pawells_graphql_server::export_sdl;

#[test]
fn the_committed_schema_is_current() {
    let committed = include_str!("../../../testdata/schema.graphql").replace("\r\n", "\n");
    let (_, schema) = demo::build_server();
    assert_eq!(
        export_sdl(&schema),
        committed,
        "regenerate with: cargo run -p pawells-graphql-server --example demo -- --sdl"
    );
}
