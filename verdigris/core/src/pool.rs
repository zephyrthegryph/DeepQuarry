//! A rayon pool whose threads can be joined: the DLL must not unload while
//! one of its threads still runs (BYOND frees the library at shutdown, and a
//! pool thread left winding down then executes unmapped code).
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

/// A named rayon pool, joined on [`Pool::shutdown`]. Dropping it only stops it.
pub struct Pool {
    pool: Option<rayon::ThreadPool>,
    threads: Arc<Mutex<Vec<JoinHandle<()>>>>,
}

impl Pool {
    /// `threads` threads named `{name}-N`.
    ///
    /// # Errors
    /// If the pool cannot be created.
    pub fn new(threads: usize, name: &'static str) -> Result<Self, rayon::ThreadPoolBuildError> {
        let handles = Arc::new(Mutex::new(Vec::new()));
        let spawned = Arc::clone(&handles);
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(threads.max(1))
            .spawn_handler(move |t| {
                let h = std::thread::Builder::new()
                    .name(format!("{name}-{}", t.index()))
                    .spawn(move || t.run())?;
                spawned
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .push(h);
                Ok(())
            })
            .build()?;
        Ok(Self {
            pool: Some(pool),
            threads: handles,
        })
    }

    /// False once [`Pool::shutdown`] has run.
    #[must_use]
    pub fn is_running(&self) -> bool {
        self.pool.is_some()
    }

    /// Runs `f` on the pool; a no-op after [`Pool::shutdown`].
    pub fn spawn(&self, f: impl FnOnce() + Send + 'static) {
        if let Some(p) = &self.pool {
            p.spawn(f);
        }
    }

    /// Runs `f` inside the pool and returns its result.
    ///
    /// # Panics
    /// After [`Pool::shutdown`].
    pub fn install<R: Send>(&self, f: impl FnOnce() -> R + Send) -> R {
        self.pool.as_ref().expect("pool shut down").install(f)
    }

    /// Fill disjoint output ranges and join before returning. The callback receives the
    /// first output index and that range's mutable slice. It must compute each item
    /// independently of chunk boundaries and completion order. Apply ordered effects or
    /// reductions on the caller afterwards, by walking the finished slice in index order.
    ///
    /// Empty batches do nothing. A stopped pool, one worker, or fewer than two grains
    /// of work runs inline. A zero grain means one item. A panic propagates to the
    /// caller after workers join and can leave partially updated output.
    pub fn batch_mut<T: Send>(
        &self,
        output: &mut [T],
        grain: usize,
        f: impl Fn(usize, &mut [T]) + Sync,
    ) {
        use rayon::prelude::*;

        if output.is_empty() {
            return;
        }
        let workers = self
            .pool
            .as_ref()
            .map_or(0, rayon::ThreadPool::current_num_threads);
        // Allow some load balancing for uneven items without scheduling one task per item.
        let chunks = (output.len() / grain.max(1)).min(workers.saturating_mul(4));
        if workers < 2 || chunks < 2 {
            f(0, output);
            return;
        }
        let width = output.len().div_ceil(chunks);
        self.install(|| {
            output
                .par_chunks_mut(width)
                .enumerate()
                .for_each(|(i, chunk)| f(i * width, chunk));
        });
    }

    /// Stops the pool once its queued work is done and joins every thread.
    pub fn shutdown(&mut self) {
        drop(self.pool.take());
        let me = std::thread::current().id();
        let handles = std::mem::take(
            &mut *self
                .threads
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner),
        );
        for h in handles {
            if h.thread().id() != me {
                let _ = h.join();
            }
        }
    }
}

// No `Drop` join: a pool dropped from a thread-local destructor would join
// under the Windows loader lock, which the exiting threads also need.
// Owners that must outlive no thread call [`Pool::shutdown`] explicitly.

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[test]
    fn batches_join_in_index_order_on_the_owned_pool() {
        let input: Vec<_> = (0..1031).map(|i| i * 17 + 3).collect();
        for workers in [1, 2, 4] {
            let mut pool = Pool::new(workers, "batch-test").unwrap();
            let caller = std::thread::current().id();
            for grain in [0, 1, 97, 515, 516, usize::MAX] {
                let calls = AtomicUsize::new(0);
                let mut output = vec![0; input.len()];
                let parallel = workers > 1 && grain <= input.len() / 2;
                pool.batch_mut(&mut output, grain, |start, chunk| {
                    calls.fetch_add(1, Ordering::Relaxed);
                    if parallel {
                        let worker = std::thread::current();
                        assert!(worker.name().unwrap().starts_with("batch-test-"));
                    } else {
                        assert_eq!(std::thread::current().id(), caller);
                    }
                    for (i, v) in chunk.iter_mut().enumerate() {
                        *v += input[start + i];
                    }
                });
                assert_eq!(output, input);
                let count = calls.load(Ordering::Relaxed);
                if parallel {
                    assert!((2..=4 * workers).contains(&count));
                } else {
                    assert_eq!(count, 1);
                }
            }
            pool.shutdown();
        }
    }

    #[test]
    fn empty_and_stopped_batches_do_not_dispatch() {
        let mut pool = Pool::new(2, "batch-empty").unwrap();
        pool.batch_mut::<u8>(&mut [], 0, |_, _| panic!("empty batch"));
        pool.shutdown();
        let caller = std::thread::current().id();
        let mut output = [0; 32];
        pool.batch_mut(&mut output, 1, |start, chunk| {
            assert_eq!(start, 0);
            assert_eq!(std::thread::current().id(), caller);
            chunk.fill(7);
        });
        assert_eq!(output, [7; 32]);
    }

    #[test]
    fn batch_panic_reaches_caller_and_pool_remains_usable() {
        let mut pool = Pool::new(2, "batch-panic").unwrap();
        let mut output = [0; 32];
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            pool.batch_mut(&mut output, 1, |start, chunk| {
                assert_ne!(start, 0, "worker failure");
                chunk.fill(1);
            });
        }));
        assert!(result.is_err());
        pool.batch_mut(&mut output, 1, |_, chunk| chunk.fill(2));
        assert_eq!(output, [2; 32]);
        pool.shutdown();
    }

    #[test]
    fn shutdown_finishes_queued_work_and_joins() {
        let mut pool = Pool::new(2, "test").unwrap();
        let n = Arc::new(AtomicUsize::new(0));
        for _ in 0..8 {
            let n = Arc::clone(&n);
            pool.spawn(move || {
                n.fetch_add(1, Ordering::SeqCst);
            });
        }
        pool.shutdown();
        assert_eq!(n.load(Ordering::SeqCst), 8);
        assert!(pool.threads.lock().unwrap().is_empty());
    }
}
