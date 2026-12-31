//! Who may open a WebSocket.
//!
//! A socket counts against `max_connections` for as long as it lives, and
//! until it is acknowledged against `max_unacknowledged_connections` too. When
//! either is full, the oldest socket that is not acknowledged gives way to the
//! new one, so that silent sockets cannot keep others out.

use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use tokio::sync::{OwnedSemaphorePermit, Semaphore, oneshot};

#[derive(Debug)]
pub(crate) struct Sockets {
    connections: Arc<Semaphore>,
    max_unacknowledged: usize,
    unacknowledged: Mutex<Unacknowledged>,
}

#[derive(Debug, Default)]
struct Unacknowledged {
    last_id: u64,
    /// By ID, so the oldest is first. Each holds the connection of its socket.
    sockets: BTreeMap<u64, Waiting>,
}

#[derive(Debug)]
struct Waiting {
    connection: OwnedSemaphorePermit,
    evict: oneshot::Sender<()>,
}

/// The place of a socket that is not acknowledged yet. Dropping it frees it.
#[derive(Debug)]
pub(crate) struct Ticket {
    id: u64,
    sockets: Arc<Sockets>,
}

impl Sockets {
    pub(crate) fn new(max_connections: usize, max_unacknowledged: usize) -> Arc<Self> {
        Arc::new(Self {
            connections: Arc::new(Semaphore::new(max_connections.min(Semaphore::MAX_PERMITS))),
            max_unacknowledged,
            unacknowledged: Mutex::default(),
        })
    }

    fn lock(&self) -> MutexGuard<'_, Unacknowledged> {
        // Nothing under the lock can panic half way through.
        self.unacknowledged
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// Admits a new socket, or `None` when every connection is acknowledged.
    /// The receiver is told when the socket has to give way to a newer one.
    pub(crate) fn admit(self: &Arc<Self>) -> Option<(Ticket, oneshot::Receiver<()>)> {
        if self.max_unacknowledged == 0 {
            return None;
        }
        let mut unacknowledged = self.lock();
        let free = if unacknowledged.sockets.len() < self.max_unacknowledged {
            self.connections.clone().try_acquire_owned().ok()
        } else {
            None
        };
        let connection = match free {
            Some(connection) => connection,
            // The new socket takes over the connection of the oldest.
            None => {
                let (_, oldest) = unacknowledged.sockets.pop_first()?;
                // An error means that the socket is ending anyway.
                let _ = oldest.evict.send(());
                oldest.connection
            }
        };
        let (evict, evicted) = oneshot::channel();
        unacknowledged.last_id += 1;
        let id = unacknowledged.last_id;
        unacknowledged
            .sockets
            .insert(id, Waiting { connection, evict });
        let ticket = Ticket {
            id,
            sockets: self.clone(),
        };
        Some((ticket, evicted))
    }
}

impl Ticket {
    /// Makes the socket safe from eviction and hands it its connection.
    /// `None` if it has been evicted already: it must then not be acknowledged.
    pub(crate) fn acknowledge(self) -> Option<OwnedSemaphorePermit> {
        let waiting = self.sockets.lock().sockets.remove(&self.id);
        waiting.map(|waiting| waiting.connection)
    }
}

impl Drop for Ticket {
    fn drop(&mut self) {
        self.sockets.lock().sockets.remove(&self.id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eviction_and_acknowledgement_exclude_each_other() {
        let sockets = Sockets::new(10, 1);
        let (first, mut first_evicted) = sockets.admit().unwrap();
        let (second, mut second_evicted) = sockets.admit().unwrap();

        // Evicted before it could be acknowledged: it never is.
        assert!(first_evicted.try_recv().is_ok());
        assert!(first.acknowledge().is_none());

        // Acknowledged before the next one arrives: it is never evicted.
        let connection = second.acknowledge().unwrap();
        let (third, _third_evicted) = sockets.admit().unwrap();
        assert!(second_evicted.try_recv().is_err());

        assert_eq!(sockets.connections.available_permits(), 8);
        drop((connection, third));
        assert_eq!(sockets.connections.available_permits(), 10);
        assert!(sockets.lock().sockets.is_empty());
    }

    #[test]
    fn a_full_server_gives_way_only_to_the_extent_of_the_silent_sockets() {
        let sockets = Sockets::new(2, 8);
        let connection = sockets.admit().unwrap().0.acknowledge().unwrap();
        let (silent, mut evicted) = sockets.admit().unwrap();
        let newer = sockets.admit().unwrap().0;
        assert!(evicted.try_recv().is_ok());
        drop(silent);

        let second = newer.acknowledge().unwrap();
        assert!(sockets.admit().is_none());
        drop((connection, second));
        assert!(sockets.admit().is_some());
    }
}
