//! Runtime attachments owned by the same immutable producer result.
//!
//! This capability is not serialized or an independent answer cache. The
//! consumer verifies its exact source scope and concrete type before use;
//! the producer keeps its strong source leases alive and reports their charge.
use std::any::Any;

pub trait ProducerAttachment: Any + Send + Sync {
    fn as_any(&self) -> &dyn Any;
    fn producer_scope(&self) -> &str;
    fn retained_bytes(&self) -> usize;
}
