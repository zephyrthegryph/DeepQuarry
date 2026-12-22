//! Overlapping cold requests can compute identical expanded grammar leaves.
//! Share only the immutable result of that leaf. Claims, file spans, roster
//! order and publication belong to each request. No wave survives its readers.
use super::{Contribution, CurrentContribution};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, Weak};

#[derive(Default)]
pub(crate) struct ParseWaves(Mutex<Weak<Wave>>);

type Slot = Arc<Mutex<Weak<Contribution>>>;

#[derive(Default)]
pub(in crate::frontend) struct Wave {
    slots: Mutex<HashMap<Arc<[u8]>, Slot>>,
}

impl ParseWaves {
    pub(in crate::frontend) fn join(&self) -> Arc<Wave> {
        let mut active = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(wave) = active.upgrade() {
            return wave;
        }
        let wave = Arc::new(Wave::default());
        *active = Arc::downgrade(&wave);
        wave
    }
}

impl Wave {
    pub(in crate::frontend) fn slot(&self, key: &Arc<[u8]>) -> Slot {
        self.slots
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .entry(key.clone())
            .or_default()
            .clone()
    }
}

pub(in crate::frontend) fn bind(
    value: &Weak<Contribution>,
    text: &str,
    offset: usize,
) -> Option<CurrentContribution> {
    // The locator is never authority, even for a simultaneous request.
    CurrentContribution::bind(value.upgrade()?, text, offset)
}
