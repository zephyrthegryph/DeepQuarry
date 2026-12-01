//! The Accepted reply commits this generation to draining a queued request.
use super::*;

/// Issued only while this exact daemon's retirement barrier remains open.
/// It counts in `Shared::accepted` while it lives, so retirement drains it (queued work holds no permit); it reserves no
/// capacity of its own.
pub(super) struct AcceptedRequest(Arc<Shared>);
impl Drop for AcceptedRequest {
    fn drop(&mut self) {
        self.0.accepted.fetch_sub(1, Ordering::AcqRel);
    }
}

impl Shared {
    pub(super) fn accept_request(self: &Arc<Self>) -> io::Result<AcceptedRequest> {
        // This mutex also serializes retirement and numeric permit admission.
        // A racing Retire either precedes issuance or observes a drainable
        // request; it can never invalidate a ticket after Accepted was sent.
        let _active = self
            .running
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        if self.retiring.load(Ordering::Acquire) {
            return Err(io::Error::other("daemon retiring"));
        }
        self.accepted.fetch_add(1, Ordering::AcqRel);
        Ok(AcceptedRequest(Arc::clone(self)))
    }

    /// When a retiring daemon may exit, and why. It drains every accepted request first (queued ones hold no permit, so
    /// `running` alone let a queued build's client lose its connection); idle connections that were never accepted (a Hello)
    /// do not hold it. `resident::retire_exit_due` bounds a request that never ends.
    pub(super) fn retire_exit_due(&self, incoming: bool, retiring_for: Duration) -> Option<String> {
        if incoming {
            return None;
        }
        let running = *self.running.lock().unwrap_or_else(|error| error.into_inner());
        let accepted = self.accepted.load(Ordering::Acquire);
        super::super::resident::retire_exit_due(retiring_for, running, accepted)
    }

    pub(super) fn retire(&self) {
        {
            let _active = self
                .running
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            self.retiring.store(true, Ordering::Release);
        }
        self.capacity.notify_all();
    }

    pub(super) fn acquire_accepted_until(
        self: &Arc<Self>,
        accepted: &AcceptedRequest,
        workers: usize,
        deadline: &admission_deadline::AdmissionDeadline,
    ) -> io::Result<Permit> {
        self.acquire_accepted_until_observing(accepted, workers, deadline, transport::private_bytes)
    }

    fn acquire_accepted_until_observing(
        self: &Arc<Self>,
        accepted: &AcceptedRequest,
        workers: usize,
        deadline: &admission_deadline::AdmissionDeadline,
        private_bytes: impl Fn() -> Option<u64>,
    ) -> io::Result<Permit> {
        if !Arc::ptr_eq(&accepted.0, self) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "accepted request belongs to a different daemon generation",
            ));
        }
        // Retirement closes new ticket issuance. Existing tickets still use
        // the ordinary worker/private-memory throttle and current deadline /
        // cancellation checkpoints; draining cannot oversubscribe the pool.
        self.acquire_with_admission_until_observing(workers, deadline, true, private_bytes)
    }

    /// Every project this daemon retained is gone from disk (a removed worktree), the daemon has nothing left to serve
    /// and nothing running: exit now instead of waiting for the idle timeout.
    pub(super) fn root_gone_exit_ready(&self, incoming: bool) -> bool {
        !incoming
            && housekeeping::ROOT_GONE.load(Ordering::Acquire)
            && self.slots.lock().unwrap_or_else(|e| e.into_inner()).is_empty()
            && *self.running.lock().unwrap_or_else(|e| e.into_inner()) == 0
            && self.connections.load(Ordering::Acquire) == 0
    }

    pub(super) fn exit_ready(&self, incoming: bool, idle_for: Duration) -> bool {
        // An accepted listener result has not acquired its Connection guard yet.
        // It must reach dispatch before idle exit can inspect zero counters.
        !incoming
            && (self.retiring.load(Ordering::Acquire)
                || super::super::resident::idle_exit().is_some_and(|limit| idle_for >= limit))
            && *self
                .running
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                == 0
            && self.connections.load(Ordering::Acquire) == 0
    }
}

#[cfg(test)]
#[path = "service_generation_admission_tests.rs"]
mod tests;
