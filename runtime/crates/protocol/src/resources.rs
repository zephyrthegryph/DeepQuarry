//! Resource advertisement, selection, transfer, and bundle codecs.

pub use crate::wire::{
    CACHE_LIST_TYPE, CLIENT_RESOURCE_REGISTRATION_TYPE, CompressedResourceMetadata,
    EARLY_RESOURCE_PLACEHOLDER_PAYLOAD, LARGE_FRAME_TYPE, LargeServerFrameHeader,
    RESOURCE_COMPRESSED_CHUNK_MAX, RESOURCE_EXCHANGE_TYPE, RESOURCE_NAME_TYPE, ResourceBundleEntry,
    ResourceCacheAdvertisement, ResourceComplete, ResourceContent, ResourceMetadata, ResourceName,
    ResourceRequest, ResourceTransferHeader, decode_client_resource_registration,
    decode_compressed_resource_metadata_payload, decode_large_server_frame,
    decode_large_server_frame_header, decode_resource_bundle, decode_resource_bundle_entry,
    decode_resource_cache_advertisements, decode_resource_complete,
    decode_resource_content_payload, decode_resource_metadata_payload, decode_resource_name,
    decode_resource_request, decode_resource_transfer_header,
    encode_client_resource_registration_payload, encode_compressed_resource_metadata_payload,
    encode_compressed_resource_part_payload, encode_large_server_frame,
    encode_resource_bundle_entry, encode_resource_cache_advertisements,
    encode_resource_content_payload, encode_resource_metadata_payload,
    encode_resource_name_payload, encode_resource_request_payload, encode_plain_resource_metadata,
    RESOURCE_ACTION_LOAD_RSC, RESOURCE_ACTION_OUTPUT_FILE,
};

use crate::codec::{WireDecode, WireEncode, WireError, WireReader, WireWriter};

/// Exact `0x006a` payload emitted between `0x000e` and `0x00cd` when every
/// advertised initialization resource is already present in Dream Seeker's
/// cache.
pub const ALL_RESOURCES_CACHED_PAYLOAD: [u8; 8] = [4, 0, 0, 0, 0, 0, 0, 0];

/// Capture-backed outcome of initial resource-cache negotiation.
///
/// A miss has no acknowledgement packet. An all-hit session inserts exactly
/// one `0x006a` packet carrying [`ALL_RESOURCES_CACHED_PAYLOAD`] after the
/// `0x000e` advertisements and before `0x00cd`. No partial-hit representation
/// has been observed, so it is intentionally absent from this type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResourceCacheOutcome {
    /// At least one advertised resource is absent. This includes both a total
    /// miss and a partial cache hit; neither has an acknowledgement packet.
    CacheMiss,
    AllAdvertisedResourcesCached,
}

impl ResourceCacheOutcome {
    /// Payload to send as packet `0x006a`, or `None` for a cache miss.
    pub const fn acknowledgement_payload(self) -> Option<&'static [u8; 8]> {
        match self {
            Self::CacheMiss => None,
            Self::AllAdvertisedResourcesCached => Some(&ALL_RESOURCES_CACHED_PAYLOAD),
        }
    }

    /// Reduce per-entry cache lookup results to the only two wire-visible
    /// outcomes proven for 516.1687.
    ///
    /// An empty advertisement has no negotiation packet and is represented as
    /// `CacheMiss` here. `cached` may not exceed `advertised`.
    pub const fn from_counts(advertised: usize, cached: usize) -> Result<Self, WireError> {
        if cached > advertised {
            return Err(WireError::InvalidValue {
                offset: 0,
                field: "resource cache coverage",
            });
        }
        if advertised != 0 && advertised == cached {
            Ok(Self::AllAdvertisedResourcesCached)
        } else {
            Ok(Self::CacheMiss)
        }
    }
}

/// Representation marker carried in a decompressed DreamDaemon resource
/// bundle entry.
///
/// Binary PNG and DMI captures set bit 7 after DreamDaemon rewrites both the
/// entry id and content. Compiler `.rsc` entries and plain text transfers keep
/// it clear. The low seven bits remain the compiler resource type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResourceRepresentation {
    Compiler { resource_type: u8 },
    DreamDaemonTransformed { resource_type: u8 },
}

impl ResourceRepresentation {
    pub const fn decode(wire_type: u8) -> Self {
        let resource_type = wire_type & 0x7f;
        if wire_type & 0x80 == 0 {
            Self::Compiler { resource_type }
        } else {
            Self::DreamDaemonTransformed { resource_type }
        }
    }

    pub const fn resource_type(self) -> u8 {
        match self {
            Self::Compiler { resource_type } | Self::DreamDaemonTransformed { resource_type } => {
                resource_type
            }
        }
    }

    pub const fn wire_type(self) -> u8 {
        match self {
            Self::Compiler { resource_type } => resource_type & 0x7f,
            Self::DreamDaemonTransformed { resource_type } => resource_type | 0x80,
        }
    }
}

impl ResourceBundleEntry<'_> {
    /// Interpret the proven high-bit representation marker without guessing
    /// DreamDaemon's proprietary id/content transformation.
    pub const fn representation(&self) -> ResourceRepresentation {
        ResourceRepresentation::decode(self.resource_type)
    }
}

impl<'a> WireDecode<'a> for ResourceRequest {
    fn decode(reader: &mut WireReader<'a>) -> Result<Self, WireError> {
        Ok(Self {
            resource_id: reader.read_u32_le()?,
            sentinel: reader.read_u32_le()?,
            reserved_prefix: reader.read_u8()?,
            part_index: reader.read_u16_le()?,
            reserved_suffix: reader.read_array()?,
        })
    }
}

impl WireEncode for ResourceRequest {
    fn encode(&self, writer: &mut WireWriter) -> Result<(), WireError> {
        writer.write_u32_le(self.resource_id);
        writer.write_u32_le(self.sentinel);
        writer.write_u8(self.reserved_prefix);
        writer.write_u16_le(self.part_index);
        writer.write_slice(&self.reserved_suffix);
        Ok(())
    }
}

/// Sentinel used by every capture-backed 516.1687 resource request.
pub const RESOURCE_REQUEST_SENTINEL: u32 = u32::MAX;

/// Conservative default bound for a complete advertised resource transfer.
/// Individual compressed chunks are smaller, but metadata declares the full
/// compressed and uncompressed sizes and known 516.1687 captures exceed the
/// ordinary 64 KiB frame limit.
pub const DEFAULT_MAX_RESOURCE_TRANSFER_LEN: usize = 64 * 1024 * 1024;

impl ResourceRequest {
    /// Construct the ordinary request for one metadata/chunk part.
    ///
    /// Controlled multi-part captures establish the selected part index while
    /// the other fields remain invariant. Cancellation, ranges and resume do
    /// not have distinct demonstrated wire forms, so this API deliberately
    /// does not manufacture them.
    pub const fn for_part(resource_id: u32, part_index: u16) -> Self {
        Self {
            resource_id,
            sentinel: RESOURCE_REQUEST_SENTINEL,
            reserved_prefix: 0,
            part_index,
            reserved_suffix: [0; 2],
        }
    }

    /// Validate the invariant fields of an ordinary 516.1687 part request.
    pub fn validate_516_1687(self) -> Result<Self, WireError> {
        if self.sentinel != RESOURCE_REQUEST_SENTINEL
            || self.reserved_prefix != 0
            || self.reserved_suffix != [0; 2]
        {
            return Err(WireError::InvalidValue {
                offset: 0,
                field: "resource request",
            });
        }
        Ok(self)
    }
}

/// A capture-backed `0x009f` server payload.
///
/// Classification is intentionally strict: fields which are constant in every
/// 516.1687 capture are checked rather than silently accepted. This prevents a
/// malformed metadata packet from being mistaken for an arbitrary content
/// chunk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResourceExchangePayload<'a> {
    EarlyPlaceholder,
    PlainMetadata(ResourceMetadata<'a>),
    CompressedMetadata(CompressedResourceMetadata<'a>),
    Content(ResourceContent<'a>),
}

/// Encode any capture-backed `0x009f` server form.
///
/// Borrowed metadata is reconstructed from its typed fields; constant fields
/// are validated so this function cannot emit speculative cancellation,
/// resume, or error forms.
pub fn encode_resource_exchange_payload(
    value: ResourceExchangePayload<'_>,
) -> Result<Vec<u8>, WireError> {
    match value {
        ResourceExchangePayload::EarlyPlaceholder => {
            Ok(EARLY_RESOURCE_PLACEHOLDER_PAYLOAD.to_vec())
        }
        ResourceExchangePayload::PlainMetadata(metadata) => {
            if metadata.sentinel != u32::MAX
                || metadata.part_index != 0
                || metadata.part_count != 2
                || metadata.metadata_kind != 1
                || !plain_resource_action(metadata.action)
            {
                return Err(invalid_resource_value());
            }
            encode_plain_resource_metadata(metadata).map_err(|_| invalid_resource_value())
        }
        ResourceExchangePayload::CompressedMetadata(metadata) => {
            validate_header(metadata.header, 0)?;
            if metadata.header.part_index != 0
                || metadata.metadata_kind != 1
                || metadata.action != "##action=load_rsc"
                || metadata.compression != 1
            {
                return Err(invalid_resource_value());
            }
            encode_compressed_resource_metadata_payload(
                metadata.header.transfer_id,
                metadata.header.part_count,
                metadata.uncompressed_len,
                metadata.namespace,
                metadata.compressed_len,
            )
            .map_err(|_| invalid_resource_value())
        }
        ResourceExchangePayload::Content(content) => {
            validate_header(
                ResourceTransferHeader {
                    transfer_id: content.resource_id,
                    sentinel: content.sentinel,
                    part_index: content.part_index,
                    part_count: content.part_count,
                },
                1,
            )?;
            if content.opaque_word != 0 {
                return Err(invalid_resource_value());
            }
            Ok(encode_compressed_resource_part_payload(
                content.resource_id,
                content.part_index,
                content.part_count,
                content.content,
            ))
        }
    }
}

/// The actions plain metadata carries: a cached resource (`load_rsc`) or `output(file, control)` naming its control.
fn plain_resource_action(action: &str) -> bool {
    action == RESOURCE_ACTION_LOAD_RSC
        || action
            .strip_prefix(RESOURCE_ACTION_OUTPUT_FILE)
            .is_some_and(|control| !control.is_empty() && !control.contains(';'))
}

/// Decode one `0x009f` payload, bounding both the packet and declared transfer.
pub fn decode_resource_exchange_payload(
    payload: &[u8],
    maximum: usize,
) -> Result<ResourceExchangePayload<'_>, WireError> {
    if payload.len() > maximum {
        return Err(WireError::LengthLimit {
            length: payload.len(),
            maximum,
        });
    }
    if payload == EARLY_RESOURCE_PLACEHOLDER_PAYLOAD {
        return Ok(ResourceExchangePayload::EarlyPlaceholder);
    }

    // Metadata has kind=1 at byte 16. Content chunks have a zero word there.
    if payload.get(16) == Some(&1) {
        if let Ok(metadata) = decode_compressed_resource_metadata_payload(payload) {
            validate_header(metadata.header, 0)?;
            if metadata.header.part_count < 2
                || metadata.action != "##action=load_rsc"
                || metadata.compression != 1
                || metadata.compressed_len as usize > maximum
                || metadata.uncompressed_len as usize > maximum
            {
                return Err(invalid_resource_value());
            }
            return Ok(ResourceExchangePayload::CompressedMetadata(metadata));
        }
        let metadata =
            decode_resource_metadata_payload(payload).map_err(|_| invalid_resource_value())?;
        if metadata.sentinel != u32::MAX
            || metadata.part_index != 0
            || metadata.part_count != 2
            || metadata.metadata_kind != 1
            || !plain_resource_action(metadata.action)
            || metadata.content_len as usize > maximum
        {
            return Err(invalid_resource_value());
        }
        return Ok(ResourceExchangePayload::PlainMetadata(metadata));
    }

    let content = decode_resource_content_payload(payload).map_err(|_| invalid_resource_value())?;
    validate_header(
        ResourceTransferHeader {
            transfer_id: content.resource_id,
            sentinel: content.sentinel,
            part_index: content.part_index,
            part_count: content.part_count,
        },
        1,
    )?;
    if content.opaque_word != 0 {
        return Err(invalid_resource_value());
    }
    Ok(ResourceExchangePayload::Content(content))
}

fn validate_header(header: ResourceTransferHeader, minimum_part: u32) -> Result<(), WireError> {
    if header.sentinel != u32::MAX
        || header.part_count < 2
        || header.part_index < minimum_part
        || header.part_index >= header.part_count
    {
        return Err(invalid_resource_value());
    }
    Ok(())
}

fn invalid_resource_value() -> WireError {
    WireError::InvalidValue {
        offset: 0,
        field: "resource exchange payload",
    }
}

/// I/O-free validation for the metadata/chunk ordering of one transfer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResourceTransferTracker {
    transfer_id: u32,
    part_count: u32,
    next_part: u32,
    expected_encoded_len: usize,
    received_encoded_len: usize,
    interrupted: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResourceTransferProgress {
    AwaitingPart {
        next_part: u32,
        received_encoded_len: usize,
    },
    Complete,
    Interrupted,
}

impl ResourceTransferTracker {
    pub fn from_metadata(
        metadata: ResourceExchangePayload<'_>,
        maximum: usize,
    ) -> Result<Self, WireError> {
        let (transfer_id, part_count, expected_encoded_len) = match metadata {
            ResourceExchangePayload::PlainMetadata(value) => {
                if value.sentinel != u32::MAX
                    || value.part_index != 0
                    || value.part_count != 2
                    || value.metadata_kind != 1
                    || value.action != "##action=load_rsc"
                {
                    return Err(invalid_resource_value());
                }
                (
                    value.resource_id,
                    value.part_count,
                    value.content_len as usize,
                )
            }
            ResourceExchangePayload::CompressedMetadata(value) => {
                validate_header(value.header, 0)?;
                if value.header.part_index != 0
                    || value.metadata_kind != 1
                    || value.action != "##action=load_rsc"
                    || value.compression != 1
                {
                    return Err(invalid_resource_value());
                }
                (
                    value.header.transfer_id,
                    value.header.part_count,
                    value.compressed_len as usize,
                )
            }
            _ => return Err(invalid_resource_value()),
        };
        if expected_encoded_len > maximum {
            return Err(WireError::LengthLimit {
                length: expected_encoded_len,
                maximum,
            });
        }
        // Each part after metadata contributes content. Bound the count by the
        // declared byte length so zero-sized intermediate parts cannot turn a
        // tiny transfer into an effectively unbounded state-machine workload.
        let maximum_part_count = expected_encoded_len.saturating_add(1).max(2);
        if usize::try_from(part_count).map_or(true, |count| count > maximum_part_count) {
            return Err(invalid_resource_value());
        }
        Ok(Self {
            transfer_id,
            part_count,
            next_part: 1,
            expected_encoded_len,
            received_encoded_len: 0,
            interrupted: false,
        })
    }

    pub const fn is_complete(&self) -> bool {
        !self.interrupted
            && self.next_part == self.part_count
            && self.received_encoded_len == self.expected_encoded_len
    }

    pub const fn progress(&self) -> ResourceTransferProgress {
        if self.interrupted {
            ResourceTransferProgress::Interrupted
        } else if self.is_complete() {
            ResourceTransferProgress::Complete
        } else {
            ResourceTransferProgress::AwaitingPart {
                next_part: self.next_part,
                received_encoded_len: self.received_encoded_len,
            }
        }
    }

    /// Mark local transport loss or abandonment. There is no corresponding
    /// 516.1687 cancel packet. Once interrupted, content is rejected until the
    /// same transfer is restarted from fresh metadata.
    pub const fn interrupt(&mut self) {
        self.interrupted = true;
    }

    /// Restart an interrupted transfer from part one after receiving fresh,
    /// byte-compatible metadata for the same transfer.
    ///
    /// Retained request retries return metadata and the same transfer id; no
    /// byte-range resume form is evidenced. A different transfer must use a
    /// new tracker. Validation is transactional.
    pub fn restart_from_metadata(
        &mut self,
        metadata: ResourceExchangePayload<'_>,
        maximum: usize,
    ) -> Result<(), WireError> {
        if !self.interrupted {
            return Err(invalid_resource_value());
        }
        let replacement = Self::from_metadata(metadata, maximum)?;
        if replacement.transfer_id != self.transfer_id
            || replacement.part_count != self.part_count
            || replacement.expected_encoded_len != self.expected_encoded_len
        {
            return Err(invalid_resource_value());
        }
        *self = replacement;
        Ok(())
    }

    pub fn accept(&mut self, content: ResourceContent<'_>) -> Result<(), WireError> {
        if self.interrupted
            || self.is_complete()
            || content.resource_id != self.transfer_id
            || content.sentinel != u32::MAX
            || content.part_count != self.part_count
            || content.part_index != self.next_part
            || content.opaque_word != 0
        {
            return Err(invalid_resource_value());
        }
        let received = self
            .received_encoded_len
            .checked_add(content.content.len())
            .ok_or(WireError::LengthOverflow {
                length: content.content.len(),
                field: "usize",
            })?;
        if received > self.expected_encoded_len {
            return Err(WireError::LengthLimit {
                length: received,
                maximum: self.expected_encoded_len,
            });
        }
        let next_part = self
            .next_part
            .checked_add(1)
            .ok_or(WireError::LengthOverflow {
                length: usize::try_from(self.next_part).unwrap_or(usize::MAX),
                field: "resource part index",
            })?;
        if next_part == self.part_count && received != self.expected_encoded_len {
            return Err(invalid_resource_value());
        }
        self.received_encoded_len = received;
        self.next_part = next_part;
        Ok(())
    }
}
