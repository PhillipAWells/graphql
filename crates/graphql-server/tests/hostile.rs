//! Documents that are cheap to send and expensive for the library to check.
//! Each must be refused, or its errors kept small, without the cost.

mod support;

use std::{fmt::Write, sync::mpsc, thread, time::Duration};

use axum::Router;
use pawells_graphql_server::Limits;

use serde_json::{Value, json};
use support::{builder, post_request, query, router, send};

/// Sends a query with variables, and fails rather than waiting for ever.
///
/// The server runs on a thread of its own: its checks are synchronous, so a
/// timer on the same runtime could not fire while they run.
async fn run_on(router: Router, document: &str, variables: Value) -> Value {
    let body = json!({ "query": document, "variables": variables }).to_string();
    let (sender, receiver) = mpsc::channel();
    thread::spawn(move || {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let request = post_request(Some("good"), body);
        let _ = sender.send(runtime.block_on(send(router, request)).2);
    });
    receiver
        .recv_timeout(Duration::from_secs(20))
        .expect("the server did not answer")
}

async fn run(document: &str, variables: Value) -> Value {
    run_on(router(), document, variables).await
}

/// The request is answered with exactly this one error.
fn refused(body: &Value, expected: &str) {
    let errors = body["errors"].as_array().map_or(0, Vec::len);
    let message = body["errors"][0]["message"].as_str().unwrap_or_default();
    let shown: String = body.to_string().chars().take(300).collect();
    assert!(
        errors == 1 && message.contains(expected),
        "{errors}: {shown}"
    );
}

/// `levels` fragments, each spreading the next `width` times.
fn fan_out(levels: usize, width: usize) -> String {
    let mut document = "{ ...F0 }".to_owned();
    for level in 0..levels {
        let spreads = format!("...F{} ", level + 1).repeat(width);
        let _ = write!(document, " fragment F{level} on Query {{ {spreads}}}");
    }
    let _ = write!(document, " fragment F{levels} on Query {{ __typename }}");
    document
}

#[tokio::test]
async fn fragment_fan_out_is_refused() {
    refused(
        &run(&fan_out(15, 2), json!({})).await,
        "too many selections",
    );
}

#[tokio::test]
async fn fragment_cycles_are_refused() {
    let document = "{ ...A } fragment A on Query { ...B } fragment B on Query { ...A }";
    refused(&run(document, json!({})).await, "Cannot spread fragment");
}

#[tokio::test]
async fn duplicate_arguments_are_refused_once() {
    let arguments = "value: \"x\" ".repeat(20);
    let fields = format!("echo({arguments}) ").repeat(50);
    let body = run(&format!("{{ {fields}}}"), json!({})).await;
    refused(&body, "only be one argument");
}

#[tokio::test]
async fn conflicting_fields_give_one_error() {
    let mut fields = String::new();
    for n in 0..500 {
        let _ = write!(fields, "a: echo(value: \"{n}\") ");
    }
    let body = run(&format!("{{ {fields}}}"), json!({})).await;
    refused(&body, "differing arguments");
}

#[tokio::test]
async fn too_many_arguments_are_refused() {
    let mut arguments = String::new();
    for n in 0..100 {
        let _ = write!(arguments, "a{n}: 1 ");
    }
    for document in [
        format!("{{ hello({arguments}) }}"),
        format!("{{ hello @include({arguments}) }}"),
    ] {
        refused(&run(&document, json!({})).await, "too many arguments");
    }
}

#[tokio::test]
async fn repeated_variable_uses_are_bounded() {
    let values: Vec<i64> = (0..5000).collect();
    let uses = "$v ".repeat(200);
    let in_a_directive = format!("query($v: [Int!]!) {{ hello @include(if: [{uses}]) }}");
    let spreads = "...F ".repeat(100);
    let through_a_fragment =
        format!("query($v: [Int!]!) {{ {spreads}}} fragment F on Query {{ sum(values: $v) }}");
    let with_a_default = format!(
        "query($v: [Int!]! = [{}]) {{ {spreads}}} fragment F on Query {{ sum(values: $v) }}",
        "1 ".repeat(5000)
    );
    for (document, variables) in [
        (in_a_directive, json!({ "v": values })),
        (through_a_fragment, json!({ "v": values })),
        (with_a_default, json!({})),
    ] {
        let body = run(&document, variables).await;
        refused(&body, "argument values are too large");
    }
}

#[tokio::test]
async fn repeated_literals_are_bounded() {
    let values = "1 ".repeat(5000);
    let spreads = "...F ".repeat(100);
    let document = format!("{{ {spreads}}} fragment F on Query {{ sum(values: [{values}]) }}");
    refused(
        &run(&document, json!({})).await,
        "argument values are too large",
    );
}

#[tokio::test]
async fn operations_fragments_and_variables_are_limited() {
    let mut operations = String::new();
    for n in 0..50 {
        let _ = write!(operations, "query Q{n} {{ hello }} ");
    }
    let body = run(&operations, json!({})).await;
    refused(&body, "too many operations");

    let mut spreads = String::new();
    let mut fragments = String::new();
    for n in 0..200 {
        let _ = write!(spreads, "...F{n} ");
        let _ = write!(fragments, "fragment F{n} on Query {{ hello }} ");
    }
    let body = run(&format!("{{ {spreads}}} {fragments}"), json!({})).await;
    refused(&body, "too many fragments");

    let mut definitions = String::new();
    for n in 0..200 {
        let _ = write!(definitions, "$v{n}: Int ");
    }
    let body = run(&format!("query({definitions}) {{ hello }}"), json!({})).await;
    refused(&body, "too many variables");
}

#[tokio::test]
async fn long_names_are_refused() {
    let name = "n".repeat(20_000);
    for document in [
        format!("query {name} {{ hello }}"),
        format!("{{ {name}: hello }}"),
        format!("{{ hello(a: ${name}) }}"),
    ] {
        refused(&run(&document, json!({})).await, "name is too long");
    }
}

#[tokio::test]
async fn unknown_variable_types_are_refused() {
    for ty in ["[Nope]", "[[Nope!]!]!", "Nope"] {
        let document = format!("query($v: {ty} = [1]) {{ hello }}");
        refused(&run(&document, json!({})).await, "Unknown type \"Nope\"");
    }
}

#[tokio::test]
async fn deep_bracket_nesting_is_refused_before_parsing() {
    let open = "[".repeat(100);
    let close = "]".repeat(100);
    for document in [
        format!("{{ sum(values: {open}{close}) }}"),
        format!("query($v: {open}Int{close}) {{ hello }}"),
        // Never closed: the parser would still descend.
        format!("{{ sum(values: {open}"),
        // Brackets hidden from a careless scanner.
        format!("{{ echo(value: \"\\\"\") sum(values: {open}{close}) }}"),
        format!("{{ echo(value: \"\"\"\\\"\"\" \"\"\") sum(values: {open}{close}) }}"),
        format!("# \"\n{{ sum(values: {open}{close}) }}"),
        format!("{{ echo(value: \"\\\\\") sum(values: {open}{close}) }}"),
    ] {
        refused(&run(&document, json!({})).await, "nested too deeply");
    }
}

#[tokio::test]
async fn brackets_in_strings_and_comments_do_not_count() {
    let brackets = "[{(".repeat(200);
    for document in [
        format!("{{ echo(value: \"{brackets}\") }}"),
        format!("{{ echo(value: \"\"\"{brackets} \\\"\"\" {brackets}\"\"\") }}"),
        format!("# {brackets}\r\n{{ hello }} # {brackets}"),
    ] {
        let body = run(&document, json!({})).await;
        assert!(body["errors"].is_null(), "{body}");
    }
}

/// The parser would read `""` here and go on into what follows.
#[tokio::test]
async fn an_unterminated_block_string_is_refused() {
    let open = "[".repeat(100);
    let document = format!("{{ sum(values: [\"\"\"\"x\" {open}");
    refused(&run(&document, json!({})).await, "not terminated");
}

/// Far past what could be walked: it must be answered without expanding it.
#[tokio::test]
async fn a_very_wide_fan_out_is_refused_at_once() {
    refused(
        &run(&fan_out(30, 3), json!({})).await,
        "too many selections",
    );
    refused(&run(&fan_out(100, 1), json!({})).await, "recursion depth");
}

#[tokio::test]
async fn variable_errors_cannot_multiply_with_operations() {
    let uses = "hello @include(if: $a) ".repeat(200);
    let mut document = format!("fragment F on Query {{ {uses}}} ");
    for n in 0..10 {
        let _ = write!(document, "query Q{n} {{ ...F ...F ...F ...F ...F }} ");
    }
    let body = run(&document, json!({})).await;
    refused(&body, "too many selections");
}

/// The returned schema, run without the router, has the same checks.
#[tokio::test]
async fn the_returned_schema_checks_documents_too() {
    let (_, schema) = builder().build();
    let response = schema.execute(fan_out(15, 2)).await;
    assert_eq!(response.errors.len(), 1);
    assert!(response.errors[0].message.contains("too many selections"));
}

/// `serde_json` refuses values nested past 128, before anything else sees them.
#[tokio::test]
async fn deeply_nested_variables_are_refused() {
    let nested = format!("{}{}", "[".repeat(200), "]".repeat(200));
    let body = format!(
        "{{\"query\":\"query($v: [Int!]!) {{ sum(values: $v) }}\",\"variables\":{{\"v\":{nested}}}}}"
    );
    let (status, _, _) = send(router(), post_request(Some("good"), body)).await;
    assert_eq!(status, 400);
}

/// The way Apollo, Relay and graphql-codegen clients share fragments.
#[tokio::test]
async fn shared_fragments_still_pass() {
    let document = "
        query Page($values: [Int!]!, $with: Boolean!) {
          node { ...NodeFields child { ...NodeFields child { ...NodeFields } } }
          other: node { ...NodeFields ...Deep @include(if: $with) }
          sum(values: $values)
          ...Root
          ...Root
        }
        query Unselected { ...Root }
        fragment Root on Query { __typename hello echo(value: \"a\") node { ...NodeFields } }
        fragment NodeFields on Node { __typename id ...Id ... on Node { id } }
        fragment Id on Node { id }
        fragment Deep on Node { child { ...NodeFields child { ...Id } } }";
    let body = json!({
        "query": document,
        "operationName": "Page",
        "variables": { "values": (0..5000).collect::<Vec<i64>>(), "with": true },
    });
    let (_, _, body) = send(router(), post_request(Some("good"), body.to_string())).await;
    assert!(body["errors"].is_null(), "{body}");
    assert_eq!(body["data"]["sum"], 12_497_500);
    assert_eq!(body["data"]["other"]["child"]["child"]["id"], 1);
}

/// The query of `getIntrospectionQuery()` in graphql-js, with every option.
const INTROSPECTION: &str = "
query IntrospectionQuery {
  __schema {
    description
    queryType { name kind }
    mutationType { name kind }
    subscriptionType { name kind }
    types { ...FullType }
    directives { name description isRepeatable locations args(includeDeprecated: true) { ...InputValue } }
  }
}
fragment FullType on __Type {
  kind name description specifiedByURL isOneOf
  fields(includeDeprecated: true) {
    name description args(includeDeprecated: true) { ...InputValue }
    type { ...TypeRef } isDeprecated deprecationReason
  }
  inputFields(includeDeprecated: true) { ...InputValue }
  interfaces { ...TypeRef }
  enumValues(includeDeprecated: true) { name description isDeprecated deprecationReason }
  possibleTypes { ...TypeRef }
}
fragment InputValue on __InputValue {
  name description type { ...TypeRef } defaultValue isDeprecated deprecationReason
}
fragment TypeRef on __Type {
  kind name ofType { kind name ofType { kind name ofType { kind name ofType { kind name
  ofType { kind name ofType { kind name ofType { kind name ofType { kind name
  ofType { kind name } } } } } } } } }
}";

#[tokio::test]
async fn the_standard_introspection_query_passes_when_enabled() {
    let router = builder().introspection(true).build().0;
    let body = query(router, INTROSPECTION).await;
    let shown: String = body.to_string().chars().take(300).collect();
    assert!(body["errors"].is_null(), "{shown}");
    assert!(body["data"]["__schema"]["types"].is_array());
}

/// The errors of a response stay small whatever the document repeats in them.
fn small(body: &Value) {
    let errors = body["errors"].as_array().expect("errors");
    let size = body.to_string().len();
    assert!(errors.len() <= 50, "{} errors", errors.len());
    for error in errors {
        let length = error["message"].as_str().unwrap_or_default().len();
        assert!(length <= 1024, "a message of {length} bytes");
    }
    assert!(size <= 100_000, "{size} bytes");
}

#[tokio::test]
async fn validation_errors_are_capped_in_number() {
    let mut fields = String::new();
    for n in 0..5000 {
        let _ = write!(fields, "x{n} ");
    }
    let document = format!("{{ hello }} fragment U on Query {{ {fields}}}");
    small(&run(&document, json!({})).await);
}

#[tokio::test]
async fn error_messages_are_capped_in_length() {
    let mut fields = String::new();
    for n in 0..50 {
        let _ = write!(fields, "a{n}: items(first: $f) {{ id }} ");
    }
    let document = format!("query($f: Int!) {{ {fields}}}");
    let body = run(&document, json!({ "f": "x".repeat(50_000) })).await;
    small(&body);

    // Parse errors quote the line they are on.
    let document = format!("{{ {} !", "hello ".repeat(10_000));
    small(&run(&document, json!({})).await);

    // The library quotes the name of an operation it cannot find.
    let request = json!({ "query": "{ hello }", "operationName": "n".repeat(50_000) });
    let (_, _, body) = send(router(), post_request(Some("good"), request.to_string())).await;
    small(&body);
}

#[tokio::test]
async fn the_error_caps_are_configurable() {
    let mut limits = Limits::default();
    limits.max_errors = 2;
    limits.max_error_message_bytes = 16;
    let router = builder().limits(limits).build().0;
    let body = run_on(router, "{ é1 é2 }", json!({})).await;
    assert!(body["errors"][0]["message"].as_str().unwrap().len() <= 16);

    let mut limits = Limits::default();
    limits.max_errors = 2;
    let router = builder().limits(limits).build().0;
    let body = run_on(router, "{ a b c d }", json!({})).await;
    assert_eq!(body["errors"].as_array().unwrap().len(), 2);
}

#[tokio::test]
async fn the_digits_of_numbers_count() {
    let mut limits = Limits::default();
    limits.max_input_bytes = 12_000;
    let router = builder().limits(limits).build().0;
    let values = format!("{0} -{0} ", i64::MAX).repeat(250);
    let document = format!("{{ sum(values: [{values}]) }}");
    let body = run_on(router, &document, json!({})).await;
    refused(&body, "argument values are too large");
}
