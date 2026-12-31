//! The wire contract shared with the TypeScript packages.

use pawells_graphql_server::{ErrorCode, HTTP_PATH, Limits, WS_PATH};
use serde_json::Value;

#[test]
fn the_constants_match_the_vectors() {
    let vectors: Value =
        serde_json::from_str(include_str!("../../../testdata/vectors/protocol.json")).unwrap();
    let limits = Limits::default();

    let codes: Vec<_> = ErrorCode::ALL.iter().map(|code| code.as_str()).collect();
    assert_eq!(vectors["errorCodes"], serde_json::json!(codes));
    assert_eq!(vectors["paths"]["http"], HTTP_PATH);
    assert_eq!(vectors["paths"]["ws"], WS_PATH);
    assert_eq!(vectors["maxMessageBytes"], limits.max_message_bytes);
    assert_eq!(vectors["maxMessageBytes"], limits.max_body_bytes);
    assert_eq!(
        u128::from(vectors["timingMs"]["initTimeout"].as_u64().unwrap()),
        limits.init_timeout.as_millis()
    );
    assert_eq!(
        u128::from(vectors["timingMs"]["serverIdleTimeout"].as_u64().unwrap()),
        limits.idle_timeout.as_millis()
    );
}
