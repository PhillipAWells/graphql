//! Tokens, errors and guards.

mod support;

use pawells_graphql_server::{AuthError, BearerToken, Principal};
use support::schema_builder;

#[test]
fn a_token_is_not_shown_by_debug_or_errors() {
    let token = BearerToken::new("very-private");
    assert_eq!(format!("{token:?}"), "BearerToken(<redacted>)");

    for error in [
        AuthError::Missing,
        AuthError::Invalid,
        AuthError::Expired,
        AuthError::Unavailable,
    ] {
        assert!(!format!("{error} {error:?}").contains(token.expose()));
    }
}

async fn code(field: &str, principal: Option<Principal>) -> Option<String> {
    let mut request = async_graphql::Request::new(format!("{{ {field} }}"));
    if let Some(principal) = principal {
        request = request.data(principal);
    }
    let response = schema_builder().finish().execute(request).await;
    let body = serde_json::to_value(&response).unwrap();
    body["errors"][0]["extensions"]["code"]
        .as_str()
        .map(str::to_owned)
}

#[tokio::test]
async fn guards_need_a_principal_and_the_role() {
    let user = || Some(Principal::new("alice"));
    let admin = Some(Principal::new("root").with_role("admin"));

    for field in ["secret", "admin"] {
        assert_eq!(code(field, None).await.as_deref(), Some("UNAUTHENTICATED"));
    }
    assert_eq!(code("secret", user()).await, None);
    assert_eq!(code("admin", user()).await.as_deref(), Some("FORBIDDEN"));
    assert_eq!(code("admin", admin).await, None);
}
