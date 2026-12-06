//! Content-addressed resources used by a running world.

pub mod dmb;
pub mod icon;
pub mod runtime;

use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fmt;

/// Errors produced while reading or writing BYOND random-access resource data.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RscError {
    Truncated { offset: usize, needed: usize },
    InvalidRecordFlag { offset: usize, flag: u8 },
    InvalidResource { offset: usize },
    InvalidUtf8 { offset: usize },
    LengthOverflow,
}

impl fmt::Display for RscError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Truncated { offset, needed } => {
                write!(
                    f,
                    "truncated RSC data at offset {offset} (needs {needed} more bytes)"
                )
            }
            Self::InvalidRecordFlag { offset, flag } => {
                write!(f, "invalid RAD record flag {flag:#04x} at offset {offset}")
            }
            Self::InvalidResource { offset } => {
                write!(f, "invalid RSC resource payload at offset {offset}")
            }
            Self::InvalidUtf8 { offset } => {
                write!(f, "non-UTF-8 RSC resource name at offset {offset}")
            }
            Self::LengthOverflow => f.write_str("RSC record length exceeds the format limit"),
        }
    }
}

impl std::error::Error for RscError {}

/// Parsed contents of one valid resource record in a compiler `.rsc` archive.
///
/// Both timestamps are Unix seconds. `archive_timestamp` is written when the
/// archive is built, while `original_timestamp` is the imported file's mtime.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RscResource<'a> {
    pub resource_type: u8,
    pub unique_id: u32,
    pub archive_timestamp: u32,
    pub original_timestamp: u32,
    pub name: &'a str,
    pub data: &'a [u8],
}

/// One outer RAD record. Invalid records are retained as raw bytes because
/// BYOND uses them as deleted slots and their contents need not be valid RSC.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RscRecord<'a> {
    Invalid(&'a [u8]),
    Resource(RscResource<'a>),
}

/// Decode a complete concatenated RAD/RSC record stream.
pub fn decode_rsc(input: &[u8]) -> Result<Vec<RscRecord<'_>>, RscError> {
    let mut records = Vec::new();
    let mut offset = 0;
    while offset < input.len() {
        let remaining = &input[offset..];
        if remaining.len() < 5 {
            return Err(RscError::Truncated {
                offset,
                needed: 5 - remaining.len(),
            });
        }
        let payload_len = u32::from_le_bytes(remaining[..4].try_into().unwrap()) as usize;
        let record_len = 5_usize
            .checked_add(payload_len)
            .ok_or(RscError::LengthOverflow)?;
        if remaining.len() < record_len {
            return Err(RscError::Truncated {
                offset,
                needed: record_len - remaining.len(),
            });
        }
        let payload = &remaining[5..record_len];
        match remaining[4] {
            0 => records.push(RscRecord::Invalid(payload)),
            1 => records.push(RscRecord::Resource(decode_rsc_resource(
                payload,
                offset + 5,
            )?)),
            flag => {
                return Err(RscError::InvalidRecordFlag {
                    offset: offset + 4,
                    flag,
                })
            }
        }
        offset += record_len;
    }
    Ok(records)
}

fn decode_rsc_resource(payload: &[u8], offset: usize) -> Result<RscResource<'_>, RscError> {
    if payload.len() < 18 {
        return Err(RscError::InvalidResource { offset });
    }
    let data_len = u32::from_le_bytes(payload[13..17].try_into().unwrap()) as usize;
    let name_end = payload[17..]
        .iter()
        .position(|&byte| byte == 0)
        .map(|relative| relative + 17)
        .ok_or(RscError::InvalidResource { offset })?;
    let data_start = name_end + 1;
    if payload.len().checked_sub(data_start) != Some(data_len) {
        return Err(RscError::InvalidResource { offset });
    }
    let name = std::str::from_utf8(&payload[17..name_end]).map_err(|_| RscError::InvalidUtf8 {
        offset: offset + 17,
    })?;
    Ok(RscResource {
        resource_type: payload[0],
        unique_id: u32::from_le_bytes(payload[1..5].try_into().unwrap()),
        archive_timestamp: u32::from_le_bytes(payload[5..9].try_into().unwrap()),
        original_timestamp: u32::from_le_bytes(payload[9..13].try_into().unwrap()),
        name,
        data: &payload[data_start..],
    })
}

/// Encode records losslessly. Resource lengths are derived from their data.
pub fn encode_rsc(records: &[RscRecord<'_>]) -> Result<Vec<u8>, RscError> {
    let mut output = Vec::new();
    for record in records {
        match record {
            RscRecord::Invalid(payload) => encode_rad_record(&mut output, 0, payload)?,
            RscRecord::Resource(resource) => {
                if resource.name.as_bytes().contains(&0) {
                    return Err(RscError::InvalidResource {
                        offset: output.len(),
                    });
                }
                let data_len =
                    u32::try_from(resource.data.len()).map_err(|_| RscError::LengthOverflow)?;
                let payload_len = 18_usize
                    .checked_add(resource.name.len())
                    .and_then(|len| len.checked_add(resource.data.len()))
                    .ok_or(RscError::LengthOverflow)?;
                let payload_len =
                    u32::try_from(payload_len).map_err(|_| RscError::LengthOverflow)?;
                output.extend_from_slice(&payload_len.to_le_bytes());
                output.push(1);
                output.push(resource.resource_type);
                output.extend_from_slice(&resource.unique_id.to_le_bytes());
                output.extend_from_slice(&resource.archive_timestamp.to_le_bytes());
                output.extend_from_slice(&resource.original_timestamp.to_le_bytes());
                output.extend_from_slice(&data_len.to_le_bytes());
                output.extend_from_slice(resource.name.as_bytes());
                output.push(0);
                output.extend_from_slice(resource.data);
            }
        }
    }
    Ok(output)
}

fn encode_rad_record(output: &mut Vec<u8>, flag: u8, payload: &[u8]) -> Result<(), RscError> {
    let len = u32::try_from(payload.len()).map_err(|_| RscError::LengthOverflow)?;
    output.extend_from_slice(&len.to_le_bytes());
    output.push(flag);
    output.extend_from_slice(payload);
    Ok(())
}

/// Field-level comparison of a compiler entry and its served bundle entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RscTransformComparison {
    pub outer_kind_preserved: bool,
    pub base_type_preserved: bool,
    pub transformed_bit_set: bool,
    pub unique_id_changed: bool,
    pub timestamps_preserved: bool,
    pub name_preserved: bool,
    pub data_length_preserved: bool,
    pub data_changed: bool,
}

impl RscTransformComparison {
    /// True for the shape-preserving PNG and DMI transformations observed in
    /// DreamDaemon 516.1687 captures.
    pub const fn matches_observed_binary_transform(self) -> bool {
        self.outer_kind_preserved
            && self.base_type_preserved
            && self.transformed_bit_set
            && self.unique_id_changed
            && self.timestamps_preserved
            && self.name_preserved
            && self.data_length_preserved
            && self.data_changed
    }
}

/// Compare two single resource records without claiming an encryption or hash
/// algorithm. The served record is expected to come from a decompressed
/// DreamDaemon `load_rsc` transfer.
pub fn compare_rsc_transform(
    compiler_outer_kind: u8,
    compiler: RscResource<'_>,
    served_outer_kind: u8,
    served: RscResource<'_>,
) -> RscTransformComparison {
    RscTransformComparison {
        outer_kind_preserved: compiler_outer_kind == served_outer_kind,
        base_type_preserved: compiler.resource_type & 0x7f == served.resource_type & 0x7f,
        transformed_bit_set: served.resource_type & 0x80 != 0,
        unique_id_changed: compiler.unique_id != served.unique_id,
        timestamps_preserved: compiler.archive_timestamp == served.archive_timestamp
            && compiler.original_timestamp == served.original_timestamp,
        name_preserved: compiler.name == served.name,
        data_length_preserved: compiler.data.len() == served.data.len(),
        data_changed: compiler.data != served.data,
    }
}

/// Initial state used by BYOND 516.1687 when obfuscating a transformed
/// resource identifier.
const BYOND_516_RESOURCE_ID_SEED: u32 = 0x45dd_0ba6;

/// Stateful byte transform used for binary resources by BYOND 516.1687.
///
/// DreamDaemon seeds the content stream with the compiler resource id. The
/// encoder feeds each transformed byte back into the state; the decoder feeds
/// the input transformed byte back instead. Keeping the state public through
/// this type allows callers to process large resources in arbitrary chunks
/// without buffering the complete file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Byond516ResourceTransform {
    state: u32,
}

impl Byond516ResourceTransform {
    /// Start a content transform using the compiler resource id as its seed.
    pub const fn new(compiler_resource_id: u32) -> Self {
        Self {
            state: compiler_resource_id,
        }
    }

    /// Current internal state, exposed for conformance diagnostics.
    pub const fn state(self) -> u32 {
        self.state
    }

    /// Transform compiler bytes into the representation served by
    /// DreamDaemon. Calling this repeatedly is equivalent to one call over the
    /// concatenated input.
    pub fn encode_in_place(&mut self, bytes: &mut [u8]) {
        for byte in bytes {
            let transformed = *byte ^ self.state as u8;
            *byte = transformed;
            self.state = byond_516_resource_state_step(self.state, transformed);
        }
    }

    /// Recover compiler bytes from a DreamDaemon-transformed representation.
    /// Calling this repeatedly is equivalent to one call over the concatenated
    /// input.
    pub fn decode_in_place(&mut self, bytes: &mut [u8]) {
        for byte in bytes {
            let transformed = *byte;
            *byte ^= self.state as u8;
            self.state = byond_516_resource_state_step(self.state, transformed);
        }
    }
}

/// Transform a compiler resource id into the id advertised by DreamDaemon.
pub fn byond_516_transformed_resource_id(compiler_resource_id: u32) -> u32 {
    let mut bytes = compiler_resource_id.to_le_bytes();
    let mut transform = Byond516ResourceTransform {
        state: BYOND_516_RESOURCE_ID_SEED,
    };
    transform.encode_in_place(&mut bytes);
    u32::from_le_bytes(bytes)
}

/// Transform a complete compiler resource into DreamDaemon's served bytes.
pub fn byond_516_transform_resource(compiler_resource_id: u32, compiler_bytes: &[u8]) -> Vec<u8> {
    let mut transformed = compiler_bytes.to_vec();
    Byond516ResourceTransform::new(compiler_resource_id).encode_in_place(&mut transformed);
    transformed
}

/// Recover a complete compiler resource from DreamDaemon's served bytes.
pub fn byond_516_untransform_resource(
    compiler_resource_id: u32,
    transformed_bytes: &[u8],
) -> Vec<u8> {
    let mut compiler = transformed_bytes.to_vec();
    Byond516ResourceTransform::new(compiler_resource_id).decode_in_place(&mut compiler);
    compiler
}

fn byond_516_resource_state_step(state: u32, transformed_byte: u8) -> u32 {
    let value = u32::from(transformed_byte)
        .wrapping_add(state)
        .wrapping_mul(0x1001)
        .wrapping_add(0x7ed5_5d16);
    let mixed = (value ^ (value >> 19)) ^ 0xc761_c23c;
    let value = mixed
        .wrapping_shl(5)
        .wrapping_add(mixed.wrapping_add(0x1656_67b1));
    let mixed = value.wrapping_sub(0x2c5d_9b94) ^ value.wrapping_shl(9);
    let value = mixed.wrapping_mul(9).wrapping_sub(0x028f_b93b);
    (value ^ (value >> 16)) ^ 0xb55a_4f09
}

/// A stable SHA-256 identifier for resource contents.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ResourceId([u8; 32]);

impl ResourceId {
    pub fn from_bytes(bytes: &[u8]) -> Self {
        Self(Sha256::digest(bytes).into())
    }

    pub fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }
}

impl fmt::Display for ResourceId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for byte in self.0 {
            write!(f, "{byte:02x}")?;
        }
        Ok(())
    }
}

impl fmt::Debug for ResourceId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "ResourceId({self})")
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Resource {
    pub id: ResourceId,
    pub logical_path: String,
    pub bytes: Vec<u8>,
}

/// A deterministic catalog indexed by both logical path and content hash.
#[derive(Clone, Debug, Default)]
pub struct ResourceCatalog {
    paths: BTreeMap<String, ResourceId>,
    entries: BTreeMap<ResourceId, Resource>,
}

impl ResourceCatalog {
    pub fn insert(
        &mut self,
        logical_path: impl Into<String>,
        bytes: impl Into<Vec<u8>>,
    ) -> ResourceId {
        let logical_path = logical_path.into();
        let bytes = bytes.into();
        let id = ResourceId::from_bytes(&bytes);
        self.paths.insert(logical_path.clone(), id);
        self.entries.entry(id).or_insert(Resource {
            id,
            logical_path,
            bytes,
        });
        id
    }

    pub fn id_for_path(&self, path: &str) -> Option<ResourceId> {
        self.paths.get(path).copied()
    }
    pub fn get(&self, id: ResourceId) -> Option<&Resource> {
        self.entries.get(&id)
    }
    pub fn get_path(&self, path: &str) -> Option<&Resource> {
        self.id_for_path(path).and_then(|id| self.get(id))
    }
    pub fn len(&self) -> usize {
        self.entries.len()
    }
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
    pub fn iter(&self) -> impl Iterator<Item = &Resource> {
        self.entries.values()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::read::GzDecoder;
    use std::io::Read;

    const V4_RSC: &[u8] = include_bytes!("../../../fixtures/byond-516/resource_probe_v4.rsc");

    #[test]
    fn catalog_deduplicates_identical_content() {
        let mut catalog = ResourceCatalog::default();
        let a = catalog.insert("icons/a.dmi", b"same".to_vec());
        let b = catalog.insert("icons/b.dmi", b"same".to_vec());
        assert_eq!(a, b);
        assert_eq!(catalog.len(), 1);
        assert_eq!(catalog.id_for_path("icons/b.dmi"), Some(a));
        assert_eq!(a.to_string().len(), 64);
    }

    #[test]
    fn decodes_official_516_1687_compiler_entry() {
        let records = decode_rsc(V4_RSC).unwrap();
        assert_eq!(records.len(), 1);
        let RscRecord::Resource(resource) = records[0] else {
            panic!("expected a live resource record")
        };
        assert_eq!(resource.resource_type, 0);
        assert_eq!(resource.unique_id, 0xbf88_6d72);
        assert_eq!(resource.archive_timestamp, 0x6a8f_4b34);
        assert_eq!(resource.original_timestamp, 0x6a8f_4b30);
        assert_eq!(resource.name, "probe-resource-v4.txt");
        assert_eq!(resource.data.len(), 64);
        assert_eq!(
            resource.data,
            include_bytes!("../../../fixtures/byond-516/probe-resource-v4.txt")
        );
        assert_eq!(encode_rsc(&records).unwrap(), V4_RSC);
    }

    #[test]
    fn preserves_deleted_rad_slots_without_parsing_them() {
        let bytes = [3, 0, 0, 0, 0, 0xff, 0xfe, 0xfd];
        let records = decode_rsc(&bytes).unwrap();
        assert_eq!(records, vec![RscRecord::Invalid(&bytes[5..])]);
        assert_eq!(encode_rsc(&records).unwrap(), bytes);
    }

    #[test]
    fn rejects_truncation_bad_flags_and_inconsistent_content_lengths() {
        assert!(matches!(
            decode_rsc(&V4_RSC[..4]),
            Err(RscError::Truncated { .. })
        ));
        let mut bad_flag = V4_RSC.to_vec();
        bad_flag[4] = 2;
        assert_eq!(
            decode_rsc(&bad_flag),
            Err(RscError::InvalidRecordFlag { offset: 4, flag: 2 })
        );
        let mut bad_content_len = V4_RSC.to_vec();
        bad_content_len[18..22].copy_from_slice(&65_u32.to_le_bytes());
        assert!(matches!(
            decode_rsc(&bad_content_len),
            Err(RscError::InvalidResource { .. })
        ));
    }

    #[test]
    fn classifies_observed_shape_preserving_binary_transform() {
        let source_data = [1, 2, 3, 4];
        let served_data = [4, 3, 2, 1];
        let source = RscResource {
            resource_type: 6,
            unique_id: 0x3f60_7aa3,
            archive_timestamp: 10,
            original_timestamp: 9,
            name: "image.png",
            data: &source_data,
        };
        let served = RscResource {
            resource_type: 0x86,
            unique_id: 0x3f3e_4605,
            data: &served_data,
            ..source
        };
        assert!(compare_rsc_transform(1, source, 1, served).matches_observed_binary_transform());
    }

    #[test]
    fn compiler_identity_is_stable_across_distinct_names() {
        let records = decode_rsc(include_bytes!(
            "../../../fixtures/byond-516/two_icon_probe.rsc"
        ))
        .unwrap();
        let [RscRecord::Resource(first), RscRecord::Resource(second)] = records.as_slice() else {
            panic!("expected the two controlled icon resources")
        };
        assert_eq!(first.name, "probe-icon2.dmi");
        assert_eq!(second.name, "probe-icon.dmi");
        assert_eq!(first.data, second.data);
        assert_eq!(first.unique_id, 0x1aa0_1630);
        assert_eq!(first.unique_id, second.unique_id);
    }

    #[test]
    fn exact_captured_png_transform_preserves_shape() {
        assert_captured_transform(
            include_bytes!("../../../resource_large_probe.rsc"),
            include_bytes!("../../../captures/transformed-resource-large.gz"),
            6,
            0x3f60_7aa3,
            0x3f3e_4605,
        );
    }

    #[test]
    fn exact_captured_dmi_transform_preserves_shape() {
        assert_captured_transform(
            include_bytes!("../../../resource_dmi_probe.rsc"),
            include_bytes!("../../../captures/transformed-resource-dmi.gz"),
            3,
            0x4055_0932,
            0x51e1_f294,
        );
    }

    fn assert_captured_transform(
        compiler_bytes: &[u8],
        served_gzip: &[u8],
        base_type: u8,
        compiler_id: u32,
        served_id: u32,
    ) {
        let mut served_bytes = Vec::new();
        GzDecoder::new(served_gzip)
            .read_to_end(&mut served_bytes)
            .unwrap();
        assert_eq!(served_bytes.len(), compiler_bytes.len());
        let compiler_records = decode_rsc(compiler_bytes).unwrap();
        let [RscRecord::Resource(compiler)] = compiler_records.as_slice() else {
            panic!("expected one compiler resource")
        };
        let served_records = decode_rsc(&served_bytes).unwrap();
        let [RscRecord::Resource(served)] = served_records.as_slice() else {
            panic!("expected one served resource")
        };
        assert_eq!(compiler.resource_type, base_type);
        assert_eq!(compiler.unique_id, compiler_id);
        assert_eq!(served.resource_type, base_type | 0x80);
        assert_eq!(served.unique_id, served_id);
        assert_eq!(
            byond_516_transformed_resource_id(compiler.unique_id),
            served.unique_id
        );
        assert_eq!(
            byond_516_transform_resource(compiler.unique_id, compiler.data),
            served.data
        );
        assert_eq!(
            byond_516_untransform_resource(compiler.unique_id, served.data),
            compiler.data
        );

        let split = compiler.data.len() / 3;
        let mut chunked = compiler.data.to_vec();
        let mut transform = Byond516ResourceTransform::new(compiler.unique_id);
        transform.encode_in_place(&mut chunked[..split]);
        transform.encode_in_place(&mut chunked[split..]);
        assert_eq!(chunked, served.data);
        assert!(compare_rsc_transform(1, *compiler, 1, *served).matches_observed_binary_transform());
        assert_eq!(
            encode_rsc(&[RscRecord::Resource(*served)]).unwrap(),
            served_bytes
        );
    }
}
