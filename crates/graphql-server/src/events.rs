//! Fan-out of events to subscriptions.

use futures_util::{Stream, stream};
use tokio::sync::broadcast::{self, error::RecvError};

use crate::{ErrorCode, coded_error};

/// A bounded, in-process event channel. Servers do not share events.
///
/// A subscriber that falls more than the capacity behind receives an error, and
/// its stream ends.
#[derive(Debug)]
pub struct Topic<T> {
    sender: broadcast::Sender<T>,
}

impl<T> Clone for Topic<T> {
    fn clone(&self) -> Self {
        Self {
            sender: self.sender.clone(),
        }
    }
}

impl<T: Clone + Send + 'static> Topic<T> {
    /// Keeps up to `capacity` events for slow subscribers, at least one.
    /// The capacity is rounded up to a power of two.
    pub fn new(capacity: usize) -> Self {
        let (sender, _) = broadcast::channel(capacity.clamp(1, usize::MAX / 4));
        Self { sender }
    }

    /// Sends an event and returns the number of subscribers.
    pub fn publish(&self, event: T) -> usize {
        // An error only means that nobody listens.
        self.sender.send(event).unwrap_or(0)
    }

    /// The events published from this call on, for a subscription resolver.
    pub fn subscribe(&self) -> impl Stream<Item = async_graphql::Result<T>> + Send + use<T> {
        stream::unfold(Some(self.sender.subscribe()), |receiver| async move {
            let mut receiver = receiver?;
            match receiver.recv().await {
                Ok(event) => Some((Ok(event), Some(receiver))),
                Err(RecvError::Lagged(_)) => {
                    let error = coded_error(
                        ErrorCode::Internal,
                        "the subscriber fell behind and events were lost",
                    );
                    Some((Err(error), None))
                }
                Err(RecvError::Closed) => None,
            }
        })
    }
}
