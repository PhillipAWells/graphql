//! Example server used by the end-to-end test. `--sdl` prints its schema;
//! otherwise the first argument is a loopback port, `0` by default.
//!
//! The schema items have no doc comments: they would end up in the schema.

#![allow(missing_docs)]

use std::{
    sync::{Mutex, PoisonError},
    time::{Duration, SystemTime},
};

use async_graphql::{
    Context, ID, Object, Schema, SimpleObject, Subscription,
    connection::{
        Connection, DefaultConnectionName, DefaultEdgeName, DisableNodesField, Edge, EmptyFields,
        query,
    },
    futures_util::Stream,
};
use pawells_graphql_server::{
    AuthError, Authenticator, BearerToken, ErrorCode, GraphqlServer, HTTP_PATH, Principal,
    RequireAuth, RequireRole, Topic, coded_error, export_sdl,
};

// Static tokens for tests only. Never accept fixed tokens in a real server.
pub const TEST_USER_TOKEN: &str = "test-only-user-token";
pub const TEST_ADMIN_TOKEN: &str = "test-only-admin-token";
pub const TEST_EXPIRING_TOKEN: &str = "test-only-expiring-token";
const TEST_EXPIRY: Duration = Duration::from_secs(2);

const PAGE_SIZE: i32 = 20;
const MAX_PAGE_SIZE: i32 = 50;
const MAX_MESSAGES: usize = 1000;
const MAX_TEXT_BYTES: usize = 1000;

pub struct TestAuthenticator;

impl Authenticator for TestAuthenticator {
    async fn authenticate(&self, token: &BearerToken) -> Result<Principal, AuthError> {
        match token.expose() {
            TEST_USER_TOKEN => Ok(Principal::new("user")),
            TEST_ADMIN_TOKEN => Ok(Principal::new("admin").with_role("admin")),
            TEST_EXPIRING_TOKEN => {
                Ok(Principal::new("user").with_expiry(SystemTime::now() + TEST_EXPIRY))
            }
            _ => Err(AuthError::Invalid),
        }
    }
}

#[derive(Clone, SimpleObject)]
pub struct Message {
    id: ID,
    text: String,
}

pub struct Store {
    messages: Mutex<Vec<Message>>,
    posted: Topic<Message>,
}

pub struct Query;

type Messages = Connection<
    usize,
    Message,
    EmptyFields,
    EmptyFields,
    DefaultConnectionName,
    DefaultEdgeName,
    DisableNodesField,
>;

#[Object]
impl Query {
    #[graphql(guard = "RequireAuth")]
    async fn me(&self, ctx: &Context<'_>) -> async_graphql::Result<String> {
        Ok(ctx.data::<Principal>()?.subject.clone())
    }

    #[graphql(
        guard = "RequireAuth",
        complexity = "first.unwrap_or(PAGE_SIZE).clamp(0, MAX_PAGE_SIZE) as usize * child_complexity + 1"
    )]
    async fn messages(
        &self,
        ctx: &Context<'_>,
        after: Option<String>,
        first: Option<i32>,
    ) -> async_graphql::Result<Messages> {
        if first.is_some_and(|first| first < 0) {
            return Err(coded_error(
                ErrorCode::BadUserInput,
                "first must not be negative",
            ));
        }
        let store = ctx.data::<Store>()?;
        let first = Some(first.unwrap_or(PAGE_SIZE).min(MAX_PAGE_SIZE));
        query(after, None, first, None, |after, _, first, _| async move {
            let messages = store
                .messages
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            let start = after.map_or(0, |cursor: usize| cursor.saturating_add(1));
            let start = start.min(messages.len());
            let end = start.saturating_add(first.unwrap_or(0)).min(messages.len());
            let mut connection = Connection::new(start > 0, end < messages.len());
            connection.edges.extend(
                messages[start..end]
                    .iter()
                    .enumerate()
                    .map(|(offset, message)| Edge::new(start + offset, message.clone())),
            );
            Ok::<_, async_graphql::Error>(connection)
        })
        .await
    }

    #[graphql(guard = "RequireRole::new(\"admin\")")]
    async fn audit_log(&self) -> Vec<String> {
        vec!["server started".to_owned()]
    }
}

pub struct Mutation;

#[Object]
impl Mutation {
    #[graphql(guard = "RequireAuth")]
    async fn post_message(
        &self,
        ctx: &Context<'_>,
        text: String,
    ) -> async_graphql::Result<Message> {
        if text.is_empty() || text.len() > MAX_TEXT_BYTES {
            return Err(coded_error(
                ErrorCode::BadUserInput,
                "the text is empty or too long",
            ));
        }
        let store = ctx.data::<Store>()?;
        let mut messages = store
            .messages
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if messages.len() >= MAX_MESSAGES {
            return Err(coded_error(ErrorCode::Forbidden, "the store is full"));
        }
        let message = Message {
            id: ID((messages.len() + 1).to_string()),
            text,
        };
        messages.push(message.clone());
        store.posted.publish(message.clone());
        Ok(message)
    }
}

pub struct SubscriptionRoot;

#[Subscription(name = "Subscription")]
impl SubscriptionRoot {
    #[graphql(guard = "RequireAuth")]
    async fn message_posted(
        &self,
        ctx: &Context<'_>,
    ) -> async_graphql::Result<impl Stream<Item = async_graphql::Result<Message>>> {
        Ok(ctx.data::<Store>()?.posted.subscribe())
    }
}

pub fn build_server() -> (axum::Router, Schema<Query, Mutation, SubscriptionRoot>) {
    let store = Store {
        messages: Mutex::new(Vec::new()),
        posted: Topic::new(64),
    };
    let schema = Schema::build(Query, Mutation, SubscriptionRoot).data(store);
    GraphqlServer::builder(schema, TestAuthenticator).build()
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let argument = std::env::args().nth(1);
    let (router, schema) = build_server();
    if argument.as_deref() == Some("--sdl") {
        print!("{}", export_sdl(&schema));
        return Ok(());
    }
    let port: u16 = argument.map_or(Ok(0), |port| port.parse())?;
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", port)).await?;
    println!("http://{}{HTTP_PATH}", listener.local_addr()?);
    axum::serve(listener, router).await?;
    Ok(())
}
