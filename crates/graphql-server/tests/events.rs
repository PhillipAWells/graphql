//! `Topic` fan-out.

use std::pin::pin;

use futures_util::StreamExt;
use pawells_graphql_server::Topic;

#[tokio::test]
async fn every_subscriber_gets_every_event() {
    let topic = Topic::new(4);
    assert_eq!(topic.publish(0), 0);
    let mut first = pin!(topic.subscribe());
    let mut second = pin!(topic.subscribe());

    assert_eq!(topic.publish(1), 2);
    drop(topic);

    for subscriber in [&mut first, &mut second] {
        assert_eq!(subscriber.next().await.unwrap().unwrap(), 1);
        assert!(subscriber.next().await.is_none());
    }
}

#[tokio::test]
async fn a_lagging_subscriber_gets_an_error_and_ends() {
    let topic = Topic::new(2);
    let mut subscriber = pin!(topic.subscribe());
    for event in 0..5 {
        topic.publish(event);
    }

    let error = subscriber.next().await.unwrap().unwrap_err();
    assert!(error.message.contains("fell behind"));
    assert!(subscriber.next().await.is_none());
}
