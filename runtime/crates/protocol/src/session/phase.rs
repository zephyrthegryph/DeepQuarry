/// High-level state of a BYOND interactive session after its handshake.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionPhase {
    AwaitPhaseOne,
    AwaitPhaseTwoAck,
    Initializing,
    AwaitResourceRegistration,
    Active,
    Closing,
}

/// Readiness messages observed during the tolerant initialization window.
/// They are informational: BYOND 516.1687 may reorder or repeat them, and the
/// acknowledgement is the transition boundary.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InitializationProgress {
    pub view_ready: bool,
    pub input_state: bool,
    pub acknowledged: bool,
}

impl InitializationProgress {
    pub const fn new() -> Self {
        Self {
            view_ready: false,
            input_state: false,
            acknowledged: false,
        }
    }

    pub(super) fn record_view_ready(&mut self) {
        self.view_ready = true;
    }

    pub(super) fn record_input_state(&mut self) {
        self.input_state = true;
    }

    pub(super) fn record_acknowledgement(&mut self) {
        self.acknowledged = true;
    }
}

impl Default for InitializationProgress {
    fn default() -> Self {
        Self::new()
    }
}
