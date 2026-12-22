//! Immutable compiler cache. Stage-specific payloads require caller bytecheck;
//! no semantic meaning or cross-segment pointers are trusted by this crate.
#[cfg(test)]
#[path = "../../../shared/test_scratch.rs"]
mod test_scratch;
mod segment;
mod store;
pub use segment::{
    set_compress_writes, CacheError, Limits, MappedPayload, Record, RecordKey, RecordView, Segment, SymbolText,
};
pub use store::{machine_cache_root, set_write_observer, user_cache_dir, BudgetReport, Cache, CacheSnapshot, CompactResult, EvictionReport, RejectedSegment};

#[cfg(test)]
mod tests;

mod variants;
pub use variants::{decode_variants, encode_variants};

mod sink;
pub use sink::{PublishReport, PublishSink};

mod pending;
pub use pending::PendingRecords;

mod batch;
pub use batch::{BatchReport, BatchSpool, BatchStorageView, PreparedAppend};
