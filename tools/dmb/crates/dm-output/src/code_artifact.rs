//! Source-owned runtime wire artifacts attached to the exact linked result.
//! These receipts are not serialized and do not replace raw-store ownership.
use crate::wire_image::{CodeObjectStore, VerifiedCodeHandle};
use dm_store::ProducerAttachment;
use sha2::{Digest, Sha256};
use std::{any::Any, io, sync::Arc};

pub struct CodeArtifactReceipt {
    source: Arc<CodeObjectStore>,
    handle: VerifiedCodeHandle,
    payload: Arc<[u8]>,
    scope: String,
}
impl CodeArtifactReceipt {
    pub fn producer_scope_for(source: &CodeObjectStore, width: usize) -> String {
        let mut hash = Sha256::new();
        hash.update(b"wire-code-producer-scope-v1");
        hash.update(source.cache_root().as_os_str().as_encoded_bytes());
        hash.update((width as u64).to_le_bytes());
        format!("wire-code-attachment-v1:{:x}", hash.finalize())
    }
    /// Only actual staging and authenticated source demand mint a receipt.
    /// Holding the raw payload keeps that exact producer result alive even when
    /// the shared read window or arena drops its own cache reference.
    pub fn stage(source: Arc<CodeObjectStore>, words: &[u32], width: usize) -> io::Result<Arc<Self>> {
        let handle = source.stage_words(words, width)?;
        let payload = source.restore(&handle)?;
        let scope = Self::producer_scope_for(&source, width);
        Ok(Arc::new(Self { source, handle, payload, scope }))
    }
    pub fn handle_for(&self, source: &Arc<CodeObjectStore>, width: usize) -> Option<VerifiedCodeHandle> {
        // This compares two strong source capabilities, not a persisted pointer
        // ID. A new Store wrapper is conservatively a miss even at the same path.
        if !Arc::ptr_eq(&self.source, source) || self.handle.object_width() != width {
            return None;
        }
        Some(self.handle.clone())
    }
}
impl ProducerAttachment for CodeArtifactReceipt {
    fn as_any(&self) -> &dyn Any { self }
    fn producer_scope(&self) -> &str { &self.scope }
    fn retained_bytes(&self) -> usize {
        std::mem::size_of::<Self>() + self.scope.capacity() + self.payload.len()
            + self.handle.resident_bytes() + 64
    }
}
