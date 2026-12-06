//! Client-originated generic value serialization used by commands and prompts.
//!
//! This is distinct from server stat-row values. Layouts come from the shared
//! desktop-516.1687 serializer at `byondcore.dll` VA `0x1004ba80`.

use crate::codec::{WireDecode, WireEncode, WireError, WireReader, WireWriter};
use std::collections::HashMap;
use std::collections::HashSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClientTypedValue<'a> {
    TaggedZero {
        discriminator: u8,
        scalar_bits: u32,
    },
    NumberBits(u32),
    Text(&'a [u8]),
    TaggedThree {
        first: u16,
        second: u16,
        trailing: &'a [u8],
    },
    TaggedFour(&'a [u8]),
}

/// Owned form of a client generic value for session queues and other
/// boundaries that outlive the receive buffer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OwnedClientTypedValue {
    TaggedZero {
        discriminator: u8,
        scalar_bits: u32,
    },
    NumberBits(u32),
    Text(Vec<u8>),
    TaggedThree {
        first: u16,
        second: u16,
        trailing: Vec<u8>,
    },
    TaggedFour(Vec<u8>),
}

impl From<ClientTypedValue<'_>> for OwnedClientTypedValue {
    fn from(value: ClientTypedValue<'_>) -> Self {
        match value {
            ClientTypedValue::TaggedZero {
                discriminator,
                scalar_bits,
            } => Self::TaggedZero {
                discriminator,
                scalar_bits,
            },
            ClientTypedValue::NumberBits(bits) => Self::NumberBits(bits),
            ClientTypedValue::Text(bytes) => Self::Text(bytes.to_vec()),
            ClientTypedValue::TaggedThree {
                first,
                second,
                trailing,
            } => Self::TaggedThree {
                first,
                second,
                trailing: trailing.to_vec(),
            },
            ClientTypedValue::TaggedFour(bytes) => Self::TaggedFour(bytes.to_vec()),
        }
    }
}

impl OwnedClientTypedValue {
    /// Borrow this queued value without cloning its variable-length fields.
    #[must_use]
    pub fn as_borrowed(&self) -> ClientTypedValue<'_> {
        match self {
            Self::TaggedZero {
                discriminator,
                scalar_bits,
            } => ClientTypedValue::TaggedZero {
                discriminator: *discriminator,
                scalar_bits: *scalar_bits,
            },
            Self::NumberBits(bits) => ClientTypedValue::NumberBits(*bits),
            Self::Text(bytes) => ClientTypedValue::Text(bytes),
            Self::TaggedThree {
                first,
                second,
                trailing,
            } => ClientTypedValue::TaggedThree {
                first: *first,
                second: *second,
                trailing,
            },
            Self::TaggedFour(bytes) => ClientTypedValue::TaggedFour(bytes),
        }
    }

    /// Evidence-backed semantic view matching the borrowed wire value API.
    #[must_use]
    pub fn semantic(&self) -> ClientTypedValueSemantic<'_> {
        self.as_borrowed().semantic()
    }

    /// Receiver-proven choice/list projection for queued session actions.
    #[must_use]
    pub fn choice_selection(&self) -> Option<ClientChoiceSelection<'_>> {
        self.as_borrowed().choice_selection()
    }
}

/// Evidence-backed semantic view over the five wire tags.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClientTypedValueSemantic<'a> {
    /// Exact all-zero tag-0 form used for null/empty selections.
    Null,
    /// Other tag-0 scalar forms; the discriminator namespace is not named.
    Scalar {
        discriminator: u8,
        scalar_bits: u32,
    },
    NumberBits(u32),
    Text(&'a [u8]),
    /// Tag 3 is constructed by the pinned client's reference resolver.
    Reference(ClientReferenceValue<'a>),
    /// Alternate string tag. The pinned server converts it to DM text for
    /// choice and file prompts; stock-client file staging remains separate.
    AlternateText(&'a [u8]),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClientReferenceValue<'a> {
    pub kind: u16,
    /// `0xffff` is the serializer's ordinary unresolved/default sentinel.
    pub index: u16,
    pub label: &'a [u8],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClientReferenceNamespaceEvidence {
    /// The pinned subtype-`0x11` resolver extracts kind from bits 24..31 and
    /// index from bits 0..11 of its packed client-local identifier. No static
    /// edge or capture equates that identifier with a world-stream atom ref.
    PackedClientIdentifierWorldMappingUnproven,
}

/// Static correlation result between generic tag-3 keys and world lifecycle
/// section 3. The two paths have different storage shapes and no shared
/// allocator/table/free call edge has been recovered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClientReferenceBridgeEvidence5161687 {
    pub producer_projection_va: u32,
    pub producer_direct_callers: [u32; 2],
    pub server_receiver_calls_producer_projection: bool,
    pub producer_kind_bits: u8,
    pub producer_index_bits: u8,
    pub lifecycle_link_width_bits: u8,
    pub lifecycle_link_field_offset: u16,
    pub shared_registration_edge_proven: bool,
    pub shared_free_edge_proven: bool,
}

pub const CLIENT_REFERENCE_BRIDGE_EVIDENCE_516_1687: ClientReferenceBridgeEvidence5161687 =
    ClientReferenceBridgeEvidence5161687 {
        producer_projection_va: 0x1006_4a50,
        producer_direct_callers: [0x1004_19af, 0x1004_bb4d],
        server_receiver_calls_producer_projection: false,
        producer_kind_bits: 8,
        producer_index_bits: 12,
        lifecycle_link_width_bits: 16,
        lifecycle_link_field_offset: 0x64,
        shared_registration_edge_proven: false,
        shared_free_edge_proven: false,
    };

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClientTagFourEvidence {
    ReceiverConvertsToDmText,
}

/// What the pinned evidence establishes when a generic value is interpreted
/// in an external-choice context.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClientChoiceValueEvidence {
    /// The exact tag-0 zero value observed for an empty/null choice.
    EmptyOrNull,
    /// Pinned server matched tag-2 text against an external list label.
    ReceiverTextLabel,
    /// Pinned server matched tag-4 alternate text against an external list label.
    ReceiverAlternateTextLabel,
    /// Structurally valid, but no retained capture proves this encoding selects
    /// a non-null choice entry.
    UnprovenNonNull,
}

/// The pinned prompt sender at `0x100418d2` forwards the already-selected
/// generic `IValue` directly to the shared serializer. It has no choice-only
/// tag or reference-to-label conversion branch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClientChoiceProducerEvidence {
    ContextFreeSelectedValueSerialization,
}

pub const CLIENT_CHOICE_PRODUCER_EVIDENCE_516_1687: ClientChoiceProducerEvidence =
    ClientChoiceProducerEvidence::ContextFreeSelectedValueSerialization;

/// Receiver-proven external-list selection carried by a shared typed value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClientChoiceSelection<'a> {
    EmptyOrNull,
    TextLabel(&'a [u8]),
    AlternateTextLabel(&'a [u8]),
}

/// Classification against the pinned stock tag-3 producer. Lossless decoding
/// permits wider words, but subtype `0x11` can only emit an eight-bit kind and
/// twelve-bit index (or the separate unresolved `0xffff` sentinel path).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClientReferenceProducerShape {
    PackedSubtype11,
    Unresolved,
    OtherLossless,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ClientReferenceObjectClass {
    Mob,
    Obj,
    Turf,
    Area,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClientReferenceClassMask(u8);

impl ClientReferenceClassMask {
    pub const fn empty() -> Self {
        Self(0)
    }
    pub const MOB: Self = Self(1 << 0);
    pub const OBJ: Self = Self(1 << 1);
    pub const TURF: Self = Self(1 << 2);
    pub const AREA: Self = Self(1 << 3);
    pub const ALL_ATOMS: Self = Self(0x0f);

    #[must_use]
    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    #[must_use]
    pub const fn contains(self, class: ClientReferenceObjectClass) -> bool {
        let bit = match class {
            ClientReferenceObjectClass::Mob => Self::MOB.0,
            ClientReferenceObjectClass::Obj => Self::OBJ.0,
            ClientReferenceObjectClass::Turf => Self::TURF.0,
            ClientReferenceObjectClass::Area => Self::AREA.0,
        };
        self.0 & bit != 0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ClientReferenceKey {
    pub kind: u8,
    pub index: u16,
}

/// Client-local CID namespaces returned by `DungClient::ValueToCid` in the
/// pinned 516.1687 client. These are deliberately not DM atom classes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum ClientCidNamespace {
    TableA = 0x01,
    TableB = 0x02,
    DirectTypeTwo = 0x0c,
    DirectTypeOne = 0x0f,
}

/// Input to the four-way `ValueToCid` switch. The table names describe
/// distinct client globals; their DM-level object classes remain unproven.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClientValueCidSource {
    DirectTypeOne {
        index: u32,
    },
    DirectTypeTwo {
        index: u32,
    },
    TableB {
        index: u32,
        requested_generation: u16,
        stored_generation: Option<u16>,
    },
    TableA {
        index: u32,
        requested_generation: u16,
        stored_generation: Option<u16>,
    },
}

impl ClientValueCidSource {
    /// Reproduce the acceptance and namespace projection at VA `0x10036cf0`.
    /// A missing table entry is stale. Generation zero on either side disables
    /// comparison; otherwise the generations must match.
    #[must_use]
    pub const fn resolve(self) -> Option<ClientReferenceKey> {
        let (namespace, index, requested_generation, stored_generation) = match self {
            Self::DirectTypeOne { index } => {
                return Some(ClientReferenceKey {
                    kind: ClientCidNamespace::DirectTypeOne as u8,
                    index: (index & ClientReferenceValue::PACKED_INDEX_MASK) as u16,
                });
            }
            Self::DirectTypeTwo { index } => {
                return Some(ClientReferenceKey {
                    kind: ClientCidNamespace::DirectTypeTwo as u8,
                    index: (index & ClientReferenceValue::PACKED_INDEX_MASK) as u16,
                });
            }
            Self::TableB {
                index,
                requested_generation,
                stored_generation,
            } => (
                ClientCidNamespace::TableB,
                index,
                requested_generation,
                stored_generation,
            ),
            Self::TableA {
                index,
                requested_generation,
                stored_generation,
            } => (
                ClientCidNamespace::TableA,
                index,
                requested_generation,
                stored_generation,
            ),
        };
        let stored_generation = match stored_generation {
            Some(generation) => generation,
            None => return None,
        };
        if requested_generation != 0
            && stored_generation != 0
            && requested_generation != stored_generation
        {
            return None;
        }
        Some(ClientReferenceKey {
            kind: namespace as u8,
            index: (index & ClientReferenceValue::PACKED_INDEX_MASK) as u16,
        })
    }
}

/// Wire-visible client CID keys currently populated by the two proven stock
/// client tables. Generation is used while accepting lifecycle mutations but
/// is not carried by generic tag 3.
#[derive(Debug, Default)]
pub struct ClientCidNamespaceState {
    table_a: HashSet<ClientReferenceKey>,
    table_b: HashMap<ClientReferenceKey, u16>,
    table_a_full: HashSet<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClientCidTarget {
    TableA { index: u32 },
    TableB { index: u32, generation: u16 },
}

impl ClientCidNamespaceState {
    pub fn assign_table_a(&mut self, index: u32) {
        self.table_a_full.insert(index);
        self.table_a.insert(ClientReferenceKey {
            kind: ClientCidNamespace::TableA as u8,
            index: (index & ClientReferenceValue::PACKED_INDEX_MASK) as u16,
        });
    }

    /// Replace table B from a successfully committed lifecycle state. This
    /// naturally removes stale generations and handles slot reuse atomically.
    pub fn replace_table_b(&mut self, slots: impl IntoIterator<Item = (u32, u16)>) {
        self.table_b.clear();
        self.table_b
            .extend(slots.into_iter().map(|(index, generation)| {
                (
                    ClientReferenceKey {
                        kind: ClientCidNamespace::TableB as u8,
                        index: (index & ClientReferenceValue::PACKED_INDEX_MASK) as u16,
                    },
                    generation,
                )
            }));
    }

    #[must_use]
    pub fn contains(&self, key: ClientReferenceKey) -> bool {
        match key.kind {
            kind if kind == ClientCidNamespace::TableA as u8 => self.table_a.contains(&key),
            kind if kind == ClientCidNamespace::TableB as u8 => self.table_b.contains_key(&key),
            _ => false,
        }
    }

    #[must_use]
    pub fn table_b_generation(&self, index: u16) -> Option<u16> {
        self.table_b
            .get(&ClientReferenceKey {
                kind: ClientCidNamespace::TableB as u8,
                index,
            })
            .copied()
    }

    /// Resolve a stock tag-3 reference to a currently live client table entry.
    /// DM class authorization is intentionally performed by a separate layer.
    #[must_use]
    pub fn resolve(&self, reference: ClientReferenceValue<'_>) -> Option<ClientCidTarget> {
        let key = reference.packed_key()?;
        self.resolve_key(key)
    }

    /// Resolve the evidence-backed kind-1 fixed mouse-header target without
    /// truncating its full `u32` table index to generic tag 3's low-12-bit
    /// projection. Mouse header kind 2 is not generic tag-3 table B.
    #[must_use]
    pub fn resolve_mouse_target(
        &self,
        reference: crate::input::MouseTargetReference,
    ) -> Option<ClientCidTarget> {
        match reference.kind {
            kind if kind == ClientCidNamespace::TableA as u8 => self
                .table_a_full
                .contains(&reference.payload)
                .then_some(ClientCidTarget::TableA {
                    index: reference.payload,
                }),
            _ => None,
        }
    }

    fn resolve_key(&self, key: ClientReferenceKey) -> Option<ClientCidTarget> {
        match key.kind {
            kind if kind == ClientCidNamespace::TableA as u8 => self
                .table_a
                .contains(&key)
                .then_some(ClientCidTarget::TableA {
                    index: u32::from(key.index),
                }),
            kind if kind == ClientCidNamespace::TableB as u8 => self
                .table_b
                .get(&key)
                .copied()
                .map(|generation| ClientCidTarget::TableB {
                    index: u32::from(key.index),
                    generation,
                }),
            _ => None,
        }
    }
}

impl ClientReferenceValue<'_> {
    /// Return the key shape produced by subtype `0x11`. This validates only
    /// wire provenance; it does not equate the key with a lifecycle atom ref.
    #[must_use]
    pub const fn packed_key(self) -> Option<ClientReferenceKey> {
        if matches!(
            self.producer_shape(),
            ClientReferenceProducerShape::PackedSubtype11
        ) {
            Some(ClientReferenceKey {
                kind: self.kind as u8,
                index: self.index,
            })
        } else {
            None
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClientReferenceRegistryError {
    Duplicate(ClientReferenceKey),
}

/// Caller-populated connection-local mapping for the proven client reference
/// key. Registration must come from the server's client-visible object table;
/// this type intentionally has no lifecycle-reference shortcut.
#[derive(Debug, Clone)]
pub struct ClientReferenceRegistry<T> {
    entries: HashMap<ClientReferenceKey, (ClientReferenceObjectClass, T)>,
}

impl<T> Default for ClientReferenceRegistry<T> {
    fn default() -> Self {
        Self {
            entries: HashMap::new(),
        }
    }
}

impl<T> ClientReferenceRegistry<T> {
    pub fn register(
        &mut self,
        key: ClientReferenceKey,
        class: ClientReferenceObjectClass,
        value: T,
    ) -> Result<(), ClientReferenceRegistryError> {
        if self.entries.contains_key(&key) {
            return Err(ClientReferenceRegistryError::Duplicate(key));
        }
        self.entries.insert(key, (class, value));
        Ok(())
    }

    #[must_use]
    pub fn resolve(
        &self,
        reference: ClientReferenceValue<'_>,
        accepted: ClientReferenceClassMask,
    ) -> Option<&T> {
        let key = reference.packed_key()?;
        let (class, value) = self.entries.get(&key)?;
        accepted.contains(*class).then_some(value)
    }

    /// Resolve a key obtained from a non-generic client field, such as the
    /// fixed mouse target header. The caller must still establish that the
    /// field's namespace/projection is the same client-visible table used at
    /// registration; this performs only connection-local lookup and DM class
    /// authorization.
    #[must_use]
    pub fn resolve_key(
        &self,
        key: ClientReferenceKey,
        accepted: ClientReferenceClassMask,
    ) -> Option<&T> {
        let (class, value) = self.entries.get(&key)?;
        accepted.contains(*class).then_some(value)
    }

    pub fn remove(&mut self, key: ClientReferenceKey) -> Option<T> {
        self.entries.remove(&key).map(|(_, value)| value)
    }
}

impl ClientReferenceValue<'_> {
    pub const UNRESOLVED_INDEX: u16 = u16::MAX;
    pub const PACKED_INDEX_MASK: u32 = 0x0fff;

    /// Reproduce the pinned 516.1687 subtype-`0x11` resolver projection.
    /// Bits 12..23 are deliberately discarded by the stock serializer.
    #[must_use]
    pub const fn from_packed_client_identifier(
        packed: u32,
        label: &[u8],
    ) -> ClientReferenceValue<'_> {
        ClientReferenceValue {
            kind: ((packed >> 24) & 0xff) as u16,
            index: (packed & Self::PACKED_INDEX_MASK) as u16,
            label,
        }
    }

    #[must_use]
    pub const fn resolved_index(self) -> Option<u16> {
        if self.index == Self::UNRESOLVED_INDEX {
            None
        } else {
            Some(self.index)
        }
    }

    #[must_use]
    pub const fn is_unresolved(self) -> bool {
        self.index == Self::UNRESOLVED_INDEX
    }

    pub const fn namespace_evidence(self) -> ClientReferenceNamespaceEvidence {
        ClientReferenceNamespaceEvidence::PackedClientIdentifierWorldMappingUnproven
    }

    #[must_use]
    pub const fn producer_shape(self) -> ClientReferenceProducerShape {
        if self.index == Self::UNRESOLVED_INDEX {
            ClientReferenceProducerShape::Unresolved
        } else if self.kind <= u8::MAX as u16 && self.index <= Self::PACKED_INDEX_MASK as u16 {
            ClientReferenceProducerShape::PackedSubtype11
        } else {
            ClientReferenceProducerShape::OtherLossless
        }
    }
}

impl<'a> ClientTypedValue<'a> {
    #[must_use]
    pub const fn tag(self) -> u8 {
        match self {
            Self::TaggedZero { .. } => 0,
            Self::NumberBits(_) => 1,
            Self::Text(_) => 2,
            Self::TaggedThree { .. } => 3,
            Self::TaggedFour(_) => 4,
        }
    }

    #[must_use]
    pub const fn number(value: f32) -> Self {
        Self::NumberBits(value.to_bits())
    }

    #[must_use]
    pub const fn as_number(self) -> Option<f32> {
        match self {
            Self::NumberBits(bits) => Some(f32::from_bits(bits)),
            _ => None,
        }
    }

    #[must_use]
    pub const fn null() -> Self {
        Self::TaggedZero {
            discriminator: 0,
            scalar_bits: 0,
        }
    }

    #[must_use]
    pub const fn reference(kind: u16, index: u16, label: &'a [u8]) -> Self {
        Self::TaggedThree {
            first: kind,
            second: index,
            trailing: label,
        }
    }

    /// Construct the tag-3 value emitted for the pinned client's internal
    /// subtype `0x11` packed identifier.
    #[must_use]
    pub const fn packed_reference(packed: u32, label: &'a [u8]) -> Self {
        let reference = ClientReferenceValue::from_packed_client_identifier(packed, label);
        Self::reference(reference.kind, reference.index, reference.label)
    }

    /// Construct the ordinary reference-resolver form whose index has not
    /// been replaced by the internal subtype-specific resolver.
    #[must_use]
    pub const fn unresolved_reference(kind: u16, label: &'a [u8]) -> Self {
        Self::reference(kind, ClientReferenceValue::UNRESOLVED_INDEX, label)
    }

    /// Contextual interpretation for a declared choice/list. Live pinned-server
    /// probes establish tag-2 and tag-4 label matching; ordinal and reference
    /// resolution remain unproven.
    #[must_use]
    pub const fn choice_evidence(self) -> ClientChoiceValueEvidence {
        match self {
            Self::TaggedZero {
                discriminator: 0,
                scalar_bits: 0,
            } => ClientChoiceValueEvidence::EmptyOrNull,
            Self::Text(_) => ClientChoiceValueEvidence::ReceiverTextLabel,
            Self::TaggedFour(_) => ClientChoiceValueEvidence::ReceiverAlternateTextLabel,
            _ => ClientChoiceValueEvidence::UnprovenNonNull,
        }
    }

    /// Return the exact external-choice selection proven by the pinned server
    /// consumer. Other scalar/reference forms remain unresolved rather than
    /// being guessed as ordinals or object-backed list entries.
    #[must_use]
    pub const fn choice_selection(self) -> Option<ClientChoiceSelection<'a>> {
        match self {
            Self::TaggedZero {
                discriminator: 0,
                scalar_bits: 0,
            } => Some(ClientChoiceSelection::EmptyOrNull),
            Self::Text(label) => Some(ClientChoiceSelection::TextLabel(label)),
            Self::TaggedFour(label) => Some(ClientChoiceSelection::AlternateTextLabel(label)),
            _ => None,
        }
    }

    /// Construct receiver-proven alternate text tag 4. This does not imply a
    /// file/path/resource value or stock-client production path.
    #[must_use]
    pub const fn alternate_text(value: &'a [u8]) -> Self {
        Self::TaggedFour(value)
    }

    pub const fn tag_four_evidence(self) -> Option<ClientTagFourEvidence> {
        match self {
            Self::TaggedFour(_) => Some(ClientTagFourEvidence::ReceiverConvertsToDmText),
            _ => None,
        }
    }

    #[must_use]
    pub const fn semantic(self) -> ClientTypedValueSemantic<'a> {
        match self {
            Self::TaggedZero {
                discriminator: 0,
                scalar_bits: 0,
            } => ClientTypedValueSemantic::Null,
            Self::TaggedZero {
                discriminator,
                scalar_bits,
            } => ClientTypedValueSemantic::Scalar {
                discriminator,
                scalar_bits,
            },
            Self::NumberBits(bits) => ClientTypedValueSemantic::NumberBits(bits),
            Self::Text(bytes) => ClientTypedValueSemantic::Text(bytes),
            Self::TaggedThree {
                first,
                second,
                trailing,
            } => ClientTypedValueSemantic::Reference(ClientReferenceValue {
                kind: first,
                index: second,
                label: trailing,
            }),
            Self::TaggedFour(bytes) => ClientTypedValueSemantic::AlternateText(bytes),
        }
    }
}

impl<'a> WireDecode<'a> for ClientTypedValue<'a> {
    fn decode(reader: &mut WireReader<'a>) -> Result<Self, WireError> {
        let offset = reader.position();
        match reader.read_u8()? {
            0 => Ok(Self::TaggedZero {
                discriminator: reader.read_u8()?,
                scalar_bits: reader.read_u32_le()?,
            }),
            1 => Ok(Self::NumberBits(reader.read_u32_le()?)),
            2 => Ok(Self::Text(reader.read_c_bytes()?)),
            3 => Ok(Self::TaggedThree {
                first: reader.read_u16_le()?,
                second: reader.read_u16_le()?,
                trailing: reader.read_c_bytes()?,
            }),
            4 => Ok(Self::TaggedFour(reader.read_c_bytes()?)),
            _ => Err(WireError::InvalidValue {
                offset,
                field: "client typed value tag",
            }),
        }
    }
}

impl WireEncode for ClientTypedValue<'_> {
    fn encode(&self, writer: &mut WireWriter) -> Result<(), WireError> {
        writer.write_u8(self.tag());
        match self {
            Self::TaggedZero {
                discriminator,
                scalar_bits,
            } => {
                writer.write_u8(*discriminator);
                writer.write_u32_le(*scalar_bits);
            }
            Self::NumberBits(bits) => writer.write_u32_le(*bits),
            Self::Text(bytes) | Self::TaggedFour(bytes) => writer.write_c_bytes(bytes)?,
            Self::TaggedThree {
                first,
                second,
                trailing,
            } => {
                writer.write_u16_le(*first);
                writer.write_u16_le(*second);
                writer.write_c_bytes(trailing)?;
            }
        }
        Ok(())
    }
}

pub fn decode_client_typed_values<'a>(
    encoded: &'a [u8],
    count: u8,
) -> Result<Vec<ClientTypedValue<'a>>, WireError> {
    let mut reader = WireReader::new(encoded);
    if usize::from(count) > reader.remaining_len() {
        return Err(WireError::LengthLimit {
            length: usize::from(count),
            maximum: reader.remaining_len(),
        });
    }
    let mut values = Vec::with_capacity(usize::from(count));
    for _ in 0..count {
        values.push(ClientTypedValue::decode(&mut reader)?);
    }
    reader.finish()?;
    Ok(values)
}
