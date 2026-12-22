//! Blocking reads are separate from CPU jobs. Only the caller's executor
//! may process the captured inputs. Each result has a stable source ordinal.
use crate::BuildExecutor;
use std::sync::{
    atomic::{AtomicUsize, Ordering},
    Mutex,
};

impl BuildExecutor {
    /// Both functions may run out of order. Consume the output in ordinal
    /// order when emitting errors, constructing tables or hashing records.
    pub fn read_pipeline<T: Send>(
        &self,
        count: usize,
        read: impl Fn(usize) -> T + Sync,
        consume: impl Fn(usize, T) + Sync,
    ) {
        if count == 0 {
            return;
        }
        let next = AtomicUsize::new(0);
        if count < 32 {
            self.scope(|scope| {
                for _ in 0..self.workers().min(count) {
                    scope.spawn(|_| loop {
                        let i = next.fetch_add(1, Ordering::Relaxed);
                        if i >= count {
                            break;
                        }
                        consume(i, read(i));
                    });
                }
            });
            return;
        }
        let readers = (self.workers() * 4).min(16);
        std::thread::scope(|threads| {
            // Keep the receiver inside this scope so a failure on the last
            // CPU worker disconnects blocked senders before the join.
            let (tx, rx) = std::sync::mpsc::sync_channel(readers);
            let rx = Mutex::new(rx);
            for _ in 0..readers {
                let tx = tx.clone();
                let next = &next;
                let read = &read;
                threads.spawn(move || loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    if i >= count || tx.send((i, read(i))).is_err() {
                        break;
                    }
                });
            }
            drop(tx);
            self.scope(|scope| {
                for _ in 0..self.workers() {
                    scope.spawn(|_| loop {
                        let message = rx.lock().unwrap().recv();
                        let Ok((i, bytes)) = message else {
                            break;
                        };
                        consume(i, bytes);
                    });
                }
            });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn work_is_delivered_once_including_partial_batches() {
        for workers in [1, 4] {
            let pool = BuildExecutor::new(workers).unwrap();
            for count in [0, 1, 31, 32, 129] {
                let slots: Vec<_> = (0..count).map(|_| AtomicUsize::new(0)).collect();
                pool.read_pipeline(
                    count,
                    |i| i + 1,
                    |i, value| {
                        assert_eq!(slots[i].swap(value, Ordering::Relaxed), 0);
                    },
                );
                for (i, slot) in slots.iter().enumerate() {
                    assert_eq!(slot.load(Ordering::Relaxed), i + 1);
                }
            }
        }
    }
    #[test]
    fn consumer_failure_releases_blocked_readers() {
        let pool = BuildExecutor::new(1).unwrap();
        assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            pool.read_pipeline(1024, |i| i, |_, _| panic!("failed consumer"));
        }))
        .is_err());
    }
}
