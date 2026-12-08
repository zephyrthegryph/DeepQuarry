//! Map, area, turf, atom, appearance, image, screen, and animation codecs.

pub use crate::wire::{
    ADDITIONAL_ATOM_LIFECYCLE_GRAMMAR_EVIDENCE_516_1687, ANIMATION_EASE_IN, ANIMATION_EASE_OUT,
    ANIMATION_FLAG_END_LOOP, ANIMATION_FLAG_END_NOW, ANIMATION_FLAG_LINEAR_TRANSFORM,
    ANIMATION_FLAG_PARALLEL, ANIMATION_FLAG_SLICE, ANIMATION_UPDATE_TYPE,
    APPEARANCE_ASSIGNMENT_TYPE, APPEARANCE_DESCRIPTION_TYPE,
    APPEARANCE_FILTER_PARAMETER_LAYOUT_516_1687, APPEARANCE_FILTER_PARAMETER_MASK_516_1687,
    AREA_APPEARANCE_STREAM_TYPE, ATOM_LIFECYCLE_FORMS_516_1687,
    ATOM_LIFECYCLE_RECEIVER_TOPOLOGY_516_1687, ATOM_LIFECYCLE_TYPE,
    AdditionalAtomLifecycleGrammarEvidence, AnimationEasing, AnimationEasingMode,
    AnimationExtendedControl, AnimationExtendedControlWireMapping, AnimationFlagEvidence,
    AnimationFlagProjectionError, AnimationFlags, AnimationUpdate, AppearanceAssignment,
    AppearanceAssignmentTarget, AppearanceCore, AppearanceDescription, AppearanceFilterHeader,
    AppearanceFilterNumericValidation, AppearanceFilterParameterDescriptor,
    AppearanceFilterParameterSemantic, AppearanceFilterParameterWireType, AppearanceFilterType,
    AppearanceIconSections, AppearanceReassignmentFields, AreaComposition, AreaInstanceAppearance,
    AtomCreationBatch, AtomCreationRecordFields, AtomLifecycleForm, AtomLifecyclePayload,
    AtomLifecycleReceiverTopology, AtomRemovalBatch, BlurFilterRecord, CLIENT_IMAGE_ADD_TYPE,
    CLIENT_IMAGE_REMOVE_TYPE, ClientImageAdd, ClientImageLocation, ClientImageLocationSelector,
    ClientImageLocationTarget, ColorMatrixFilterRecord, CombinedObjectUpdateFields,
    ContainerRelocationFields, ContainerRelocationSource,
    DEFAULT_MAX_LIFECYCLE_PARTICLE_VALUE_COUNT, DEFAULT_MAX_LIFECYCLE_PARTICLE_VALUE_DEPTH,
    DM_ANIMATION_CONTINUE, DM_ANIMATION_RELATIVE, DecodedTileAppearanceOperations,
    DirectionUpdateFields, DropShadowFilterRecord, IconMaptext,
    LIFECYCLE_PARTICLE_PROPERTY_CODES_516_1687, LIFECYCLE_RECEIVER_EFFECTS_516_1687,
    LIFECYCLE_SECTION_COVERAGE_516_1687, LIFECYCLE_SECTION_DESCRIPTORS_516_1687,
    LIFECYCLE_SECTION_SEMANTICS_516_1687, LifecycleHeader5161687, LifecycleInterpolatedPosition,
    LifecycleInterpolatedPositionState, LifecycleInterpolationScalar, LifecycleMixedCodecContext,
    LifecycleMixedPacket, LifecycleMixedRecord, LifecyclePackedRectangle,
    LifecycleParticleProperty, LifecycleParticlePropertyState, LifecycleParticleValue,
    LifecycleReceiverEffect, LifecycleRectangleState, LifecycleReferenceLink,
    LifecycleReferenceLinkState, LifecycleReferencePair, LifecycleReferenceWidth,
    LifecycleSection2Coordinates, LifecycleSectionCoverage, LifecycleSectionDescriptor,
    LifecycleSectionSemantic, LifecycleTypedValueEntry, LifecycleVisualScalarEncoding,
    LifecycleVisualStateBlock, MAP_DETACH_REINSERT_GRAMMAR_EVIDENCE_516_1687,
    MAP_INITIALIZATION_TYPE, MAP_RELOCATION_GRAMMAR_BOUNDARY_516_1687,
    MAP_UPDATE_GENERIC_VALUE_EVIDENCE_516_1687, MapDetachReinsertGrammarEvidence,
    MapInitializationPrefix, MapInternalValue, MapInternalValueCodecContext, MapInternalValueState,
    MapPostSections5161687, MapPostSectionsState5161687, MapRelocationGrammarBoundary5161687,
    MapSection9Entry5161687, MapSection9State5161687, MapSection9Value5161687,
    MapSection10VisualReset5161687, MapUpdateCommonBlock5161687, MapUpdateExtendedFlags,
    MapUpdateExtendedPayload5161687, MapUpdateForm, MapUpdateGenericValueEvidence5161687,
    MapUpdateHeaderFlags, MapUpdatePayload, MapUpdatePrefix5161687, MapUpdatePrefixState5161687,
    MapWindowPrefix, MapWorldUpdate5161687, MapWorldUpdateSections5161687,
    ObjectSpatialUpdateFields, OpaqueAtomLifecycleEvidence, OpaqueMapUpdateEvidence,
    OutlineFilterRecord, PINNED_LIFECYCLE_VISUAL_SCALAR_ENCODING_516_1687,
    PINNED_SCREEN_REMOVAL_TRAILER_516_1687, ParallelAnimationContinuation, SCREEN_UPDATE_TYPE,
    ScreenAddition, ScreenOperation, ScreenRemoval, ScreenUpdate, SerialAnimationContinuation,
    SerialAnimationStep, SpatialUpdateAxis, SpatialUpdateCoordinates, TURF_APPEARANCE_STREAM_TYPE,
    TileAppearanceOperation, TileAppearanceStream, VIEW_BOUNDS_TYPE, VIEWPORT_UPDATE_TYPE,
    ViewLayout, classify_map_update, decode_animation_update, decode_appearance_assignment,
    decode_appearance_core, decode_appearance_description, decode_appearance_icon_sections,
    decode_area_composition, decode_area_composition_structural, decode_atom_creation_batch,
    decode_atom_creation_record_fields, decode_atom_lifecycle_payload_bounded,
    decode_atom_removal_batch, decode_blur_shadow_filter_pair, decode_client_image_add,
    decode_client_image_location, decode_client_image_remove, decode_combined_object_update_fields,
    decode_container_relocation_fields, decode_direction_update_fields,
    decode_icon_appearance_optional_mask, decode_icon_filter_header, decode_icon_filter_sequence,
    decode_icon_maptext, decode_icon_overlay_ids, decode_icon_screen_loc, decode_icon_transform,
    decode_icon_underlay_ids, decode_initial_atom_record_reference,
    decode_lifecycle_header_516_1687, decode_lifecycle_interpolated_position,
    decode_lifecycle_mixed_packet, decode_lifecycle_packed_rectangle,
    decode_lifecycle_particle_properties, decode_lifecycle_particle_value,
    decode_lifecycle_reference_link, decode_lifecycle_typed_value_list,
    decode_lifecycle_visual_state_block, decode_map_initialization_prefix,
    decode_map_internal_value, decode_map_post_sections_516_1687,
    decode_map_section_9_entries_516_1687, decode_map_update_payload_bounded,
    decode_map_update_prefix_516_1687, decode_map_window_prefix, decode_map_world_update_516_1687,
    decode_object_spatial_update_fields, decode_parallel_animation_continuation,
    decode_screen_addition, decode_screen_removal, decode_screen_updates,
    decode_single_blur_filter, decode_single_color_matrix_filter, decode_single_drop_shadow_filter,
    decode_single_outline_filter, decode_spatial_update_coordinates, decode_stat_panel_update,
    decode_stat_rows, decode_tile_appearance_operations, decode_tile_appearance_stream,
    decode_view_bounds, encode_animation_update_payload, encode_appearance_assignment_payload,
    encode_appearance_description_payload, encode_area_composition,
    encode_atom_creation_batch_payload, encode_atom_lifecycle_payload,
    encode_atom_removal_batch_payload, encode_icon_filter_block, encode_lifecycle_header_516_1687,
    encode_lifecycle_interpolated_position, encode_lifecycle_mixed_packet,
    encode_lifecycle_packed_rectangle, encode_lifecycle_particle_properties,
    encode_lifecycle_particle_value, encode_lifecycle_reference_link,
    encode_lifecycle_typed_value_list, encode_lifecycle_visual_state_block,
    encode_map_initialization_prefix_payload, encode_map_internal_value,
    encode_map_post_sections_516_1687, encode_map_section_9_entries_516_1687,
    encode_map_update_payload, encode_map_update_prefix_516_1687, encode_map_world_update_516_1687,
    encode_parallel_animation_payload, encode_tile_appearance_operations, encode_tile_region, tile_run_operations,
    encode_tile_appearance_stream_payload, encode_view_bounds_payload,
    encode_viewport_delta_code_payload, encode_viewport_initial_index_payload,
    expand_area_composition_instances, expand_tile_appearance_operations,
    lifecycle_reference_width_bytes, validate_area_composition_tiles,
    validate_known_filter_numeric_safety,
};

use crate::codec::WireError;
use crate::transport::DecodeError;
use std::collections::{HashMap, HashSet};

/// Transactional connection state for canonical `0x0007` counted world
/// updates. The prefix's sticky internal value is committed only after the
/// entire owned update can be encoded and therefore satisfies every section
/// invariant.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MapWorldUpdateState5161687 {
    prefix: MapUpdatePrefixState5161687,
    applied_updates: u64,
    last_section_counts: [usize; 10],
}

impl MapWorldUpdateState5161687 {
    pub const fn prefix(&self) -> &MapUpdatePrefixState5161687 {
        &self.prefix
    }
    pub const fn applied_updates(&self) -> u64 {
        self.applied_updates
    }
    pub const fn last_section_counts(&self) -> [usize; 10] {
        self.last_section_counts
    }

    pub fn apply(
        &mut self,
        update: &MapWorldUpdate5161687,
        context: MapInternalValueCodecContext,
    ) -> Result<(), WireError> {
        // Validate all late/terminal invariants before mutating sticky state.
        encode_map_world_update_516_1687(update, context)?;
        let s = &update.sections;
        let counts = [
            s.section_1.len(),
            s.section_2.len(),
            s.section_3.len(),
            s.section_4.len(),
            s.section_5.len(),
            s.section_6.len(),
            s.section_7.len(),
            s.section_8.len(),
            s.section_9.len(),
            s.section_10.len(),
        ];
        let mut next = self.clone();
        next.prefix.commit_validated(&update.prefix);
        next.applied_updates =
            next.applied_updates
                .checked_add(1)
                .ok_or(WireError::InvalidValue {
                    offset: 0,
                    field: "map world update count",
                })?;
        next.last_section_counts = counts;
        *self = next;
        Ok(())
    }
}

/// Per-connection projection of the canonical mixed lifecycle stream.
/// `apply` validates into a clone and commits only after every section has
/// succeeded, so a malformed late section cannot partially mutate ownership.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LifecycleMixedState {
    live: HashSet<u32>,
    coordinates: HashMap<u32, [u16; 2]>,
    reference_links: HashMap<u32, u32>,
    directions: HashMap<u32, u8>,
    appearances: HashMap<u32, u32>,
    rectangles_6: HashMap<u32, LifecyclePackedRectangle>,
    rectangles_7: HashMap<u32, LifecyclePackedRectangle>,
    interpolated: HashMap<u32, LifecycleInterpolatedPosition>,
    typed_values: HashMap<u32, Vec<LifecycleTypedValueEntry>>,
    visual_states: HashMap<u32, LifecycleVisualStateBlock>,
}

impl LifecycleMixedState {
    pub fn is_live(&self, reference: u32) -> bool {
        self.live.contains(&reference)
    }
    pub fn coordinates(&self, reference: u32) -> Option<[u16; 2]> {
        self.coordinates.get(&reference).copied()
    }
    pub fn reference_link(&self, reference: u32) -> Option<u32> {
        self.reference_links.get(&reference).copied()
    }
    pub fn direction(&self, reference: u32) -> Option<u8> {
        self.directions.get(&reference).copied()
    }
    pub fn appearance(&self, reference: u32) -> Option<u32> {
        self.appearances.get(&reference).copied()
    }
    pub fn typed_values(&self, reference: u32) -> Option<&[LifecycleTypedValueEntry]> {
        self.typed_values.get(&reference).map(Vec::as_slice)
    }
    pub fn visual_state(&self, reference: u32) -> Option<&LifecycleVisualStateBlock> {
        self.visual_states.get(&reference)
    }

    pub fn apply(
        &mut self,
        packet: &LifecycleMixedPacket,
        context: LifecycleMixedCodecContext,
    ) -> Result<(), WireError> {
        let mut next = self.clone();
        if packet.header.resets_receiver_state() {
            next = Self::default();
        }
        for record in &packet.section_1 {
            next.live.remove(&record.primary);
            next.coordinates.remove(&record.primary);
            next.reference_links.remove(&record.primary);
            next.directions.remove(&record.primary);
            next.appearances.remove(&record.primary);
            next.rectangles_6.remove(&record.primary);
            next.rectangles_7.remove(&record.primary);
            next.interpolated.remove(&record.primary);
            next.typed_values.remove(&record.primary);
            next.visual_states.remove(&record.primary);
        }
        for record in &packet.section_2 {
            let position = record
                .value
                .resolved(context.legacy_section_2_origin)
                .ok_or(WireError::InvalidValue {
                    offset: 0,
                    field: "legacy section-2 resolved coordinates",
                })?;
            next.live.insert(record.primary);
            next.coordinates.insert(record.primary, position);
        }
        let require_live = |state: &Self, reference| {
            state
                .live
                .contains(&reference)
                .then_some(())
                .ok_or(WireError::InvalidValue {
                    offset: 0,
                    field: "mixed lifecycle primary ownership",
                })
        };
        for record in &packet.section_3 {
            require_live(&next, record.primary)?;
            require_live(&next, record.value.secondary)?;
            next.reference_links
                .insert(record.primary, record.value.secondary);
        }
        for record in &packet.section_4 {
            require_live(&next, record.primary)?;
            next.directions.insert(record.primary, record.value);
        }
        for record in &packet.section_5 {
            require_live(&next, record.primary)?;
            next.appearances
                .insert(record.primary, record.value.secondary);
        }
        for record in &packet.section_6 {
            require_live(&next, record.primary)?;
            next.rectangles_6.insert(record.primary, record.value);
        }
        for record in &packet.section_7 {
            require_live(&next, record.primary)?;
            next.rectangles_7.insert(record.primary, record.value);
        }
        for record in &packet.section_8 {
            require_live(&next, record.primary)?;
            next.interpolated.insert(record.primary, record.value);
        }
        for record in &packet.section_9 {
            require_live(&next, record.primary)?;
            next.typed_values
                .insert(record.primary, record.value.clone());
        }
        if let Some(record) = &packet.section_10 {
            require_live(&next, record.primary)?;
            next.visual_states
                .insert(record.primary, record.value.clone());
        }
        *self = next;
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ActiveAnimationState {
    pub sequence: u32,
    pub step_count: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnimationStateError {
    InvalidActiveShape,
    UnknownCompletion(u16),
    StaleSequence {
        reference: u16,
        current: u32,
        received: u32,
    },
    InvalidParallelContinuation,
}

#[derive(Debug, Clone, Default)]
pub struct AnimationStateTracker {
    active: HashMap<u16, ActiveAnimationState>,
}

impl AnimationStateTracker {
    pub fn active(&self, reference: u16) -> Option<ActiveAnimationState> {
        self.active.get(&reference).copied()
    }

    pub fn apply(&mut self, update: &AnimationUpdate) -> Result<(), AnimationStateError> {
        if !update.active {
            if self.active.remove(&update.reference).is_none() {
                return Err(AnimationStateError::UnknownCompletion(update.reference));
            }
            return Ok(());
        }
        let (Some(duration), Some(sequence), Some(flags), Some(easing)) = (
            update.duration,
            update.sequence,
            update.flags,
            update.easing,
        ) else {
            return Err(AnimationStateError::InvalidActiveShape);
        };
        if !duration.is_finite() || duration < 0.0 {
            return Err(AnimationStateError::InvalidActiveShape);
        }
        let _ = AnimationEasing(easing);
        if let Some(current) = self.active(update.reference)
            && sequence < current.sequence
        {
            return Err(AnimationStateError::StaleSequence {
                reference: update.reference,
                current: current.sequence,
                received: sequence,
            });
        }
        let step_count = if let Some(step) = update.parallel_continuation {
            let continuation_flags = AnimationFlags(step[17]);
            let chain_index = u32::from_le_bytes(step[22..26].try_into().expect("fixed step"));
            let reserved = u16::from_le_bytes(step[26..28].try_into().expect("fixed step"));
            if !continuation_flags.parallel()
                || chain_index == 0
                || reserved != 0
                || AnimationFlags(flags).unknown_bits() != 0
            {
                return Err(AnimationStateError::InvalidParallelContinuation);
            }
            chain_index
        } else if let Some(serial) = update.serial_continuation {
            if serial
                .steps()
                .iter()
                .any(|step| !step.duration.is_finite() || step.duration < 0.0)
            {
                return Err(AnimationStateError::InvalidActiveShape);
            }
            u32::from(serial.step_count()) + 1
        } else {
            1
        };
        self.active.insert(
            update.reference,
            ActiveAnimationState {
                sequence,
                step_count,
            },
        );
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClientVisualStateError {
    InvalidScreenRecord,
    DuplicateScreenIndex(u32),
    UnknownScreenIndex(u32),
    DuplicateImageHandle(u32),
    UnknownImageHandle(u32),
    InvalidImageLocation,
    UnknownAppearance(u32),
    UnknownAtomReference(u16),
}

#[derive(Debug, Clone)]
pub struct ClientVisualStateTracker {
    tile_count: usize,
    appearances: HashSet<u32>,
    atom_references: HashSet<u16>,
    screen: HashMap<u32, ScreenAddition>,
    images: HashMap<u32, (u32, ClientImageLocation)>,
}

impl ClientVisualStateTracker {
    pub fn new(tile_count: usize) -> Self {
        Self {
            tile_count,
            appearances: HashSet::new(),
            atom_references: HashSet::new(),
            screen: HashMap::new(),
            images: HashMap::new(),
        }
    }
    pub fn screen(&self, index: u32) -> Option<ScreenAddition> {
        self.screen.get(&index).copied()
    }
    pub fn image(&self, handle: u32) -> Option<(u32, ClientImageLocation)> {
        self.images.get(&handle).copied()
    }

    pub fn register_appearance(&mut self, appearance_id: u32) {
        self.appearances.insert(appearance_id);
    }

    pub fn register_atom_reference(&mut self, reference: u16) {
        self.atom_references.insert(reference);
    }

    /// Replace visual ownership with the authoritative live atom references
    /// from the connection's lifecycle state.
    pub fn replace_atom_references(&mut self, references: impl IntoIterator<Item = u16>) {
        self.atom_references.clear();
        self.atom_references.extend(references);
    }

    pub fn has_registered_atom_reference(&self, reference: u16) -> bool {
        self.atom_references.contains(&reference)
    }

    pub fn apply_screen_updates(
        &mut self,
        updates: &[ScreenUpdate<'_>],
    ) -> Result<(), ClientVisualStateError> {
        let mut next = self.screen.clone();
        for &update in updates {
            match update.operation {
                2 => {
                    let value = decode_screen_addition(update)
                        .map_err(|_| ClientVisualStateError::InvalidScreenRecord)?;
                    if value.control_word != 2 {
                        return Err(ClientVisualStateError::InvalidScreenRecord);
                    }
                    if !self.atom_references.contains(&value.reference) {
                        return Err(ClientVisualStateError::UnknownAtomReference(
                            value.reference,
                        ));
                    }
                    if !self.appearances.contains(&value.appearance_id) {
                        return Err(ClientVisualStateError::UnknownAppearance(
                            value.appearance_id,
                        ));
                    }
                    if next.insert(value.screen_index, value).is_some() {
                        return Err(ClientVisualStateError::DuplicateScreenIndex(
                            value.screen_index,
                        ));
                    }
                }
                1 => {
                    let value = decode_screen_removal(update)
                        .map_err(|_| ClientVisualStateError::InvalidScreenRecord)?;
                    if !value.matches_pinned_516_1687() {
                        return Err(ClientVisualStateError::InvalidScreenRecord);
                    }
                    if next.remove(&value.screen_index).is_none() {
                        return Err(ClientVisualStateError::UnknownScreenIndex(
                            value.screen_index,
                        ));
                    }
                }
                _ => return Err(ClientVisualStateError::InvalidScreenRecord),
            }
        }
        self.screen = next;
        Ok(())
    }

    pub fn add_image(&mut self, image: ClientImageAdd<'_>) -> Result<(), ClientVisualStateError> {
        if !self.appearances.contains(&image.appearance_id) {
            return Err(ClientVisualStateError::UnknownAppearance(
                image.appearance_id,
            ));
        }
        let encoded = encode_client_image_add_payload(image);
        let location = decode_client_image_location(&encoded)
            .map_err(|_| ClientVisualStateError::InvalidImageLocation)?;
        let invalid_target = match location
            .target()
            .map_err(|_| ClientVisualStateError::InvalidImageLocation)?
        {
            ClientImageLocationTarget::TurfIndex(index) => {
                usize::try_from(index).map_or(true, |value| value >= self.tile_count)
            }
            ClientImageLocationTarget::ImplicitObject
            | ClientImageLocationTarget::ImplicitMob
            | ClientImageLocationTarget::Unknown { .. } => false,
        };
        if invalid_target {
            return Err(ClientVisualStateError::InvalidImageLocation);
        }
        if self.images.contains_key(&image.image_handle) {
            return Err(ClientVisualStateError::DuplicateImageHandle(
                image.image_handle,
            ));
        }
        self.images
            .insert(image.image_handle, (image.appearance_id, location));
        Ok(())
    }

    pub fn remove_image(&mut self, handle: u32) -> Result<(), ClientVisualStateError> {
        if self.images.remove(&handle).is_none() {
            return Err(ClientVisualStateError::UnknownImageHandle(handle));
        }
        Ok(())
    }
}

/// Encode the capture-backed `0x0033` client-image addition envelope.
pub fn encode_client_image_add_payload(value: ClientImageAdd<'_>) -> Vec<u8> {
    let mut out = Vec::with_capacity(8 + value.data.len());
    out.extend_from_slice(&value.image_handle.to_le_bytes());
    out.extend_from_slice(&value.appearance_id.to_le_bytes());
    out.extend_from_slice(value.data);
    out
}

/// Canonical encoder for the fixed 15-byte image-add form. Unknown selectors
/// remain lossless, while proven selectors must satisfy their value contract.
pub fn encode_validated_client_image_add_payload(
    value: ClientImageAdd<'_>,
) -> Result<Vec<u8>, WireError> {
    if value.data.len() != 7 {
        return Err(WireError::InvalidValue {
            offset: 8,
            field: "client image location length",
        });
    }
    let encoded = encode_client_image_add_payload(value);
    decode_client_image_location(&encoded)
        .and_then(ClientImageLocation::target)
        .map_err(|_| WireError::InvalidValue {
            offset: 8,
            field: "client image location",
        })?;
    Ok(encoded)
}

/// Encode the exact `0x0034` image-handle removal payload.
pub const fn encode_client_image_remove_payload(image_handle: u32) -> [u8; 4] {
    image_handle.to_le_bytes()
}

/// Encode a complete `0x0076` batch. Its length byte is an absolute end offset
/// within the packet, as proven by the captured multi-record form.
pub fn encode_screen_updates_payload(updates: &[ScreenUpdate<'_>]) -> Result<Vec<u8>, WireError> {
    let total = updates.iter().try_fold(0usize, |offset, update| {
        if update.data.is_empty() {
            return Err(WireError::InvalidValue {
                offset,
                field: "screen update data",
            });
        }
        offset
            .checked_add(2 + update.data.len())
            .ok_or(WireError::LengthOverflow {
                length: update.data.len(),
                field: "usize",
            })
    })?;
    if total > usize::from(u8::MAX) {
        return Err(WireError::LengthOverflow {
            length: total,
            field: "u8 screen update end offset",
        });
    }
    let mut out = Vec::with_capacity(total);
    for update in updates {
        out.push(update.operation);
        let end = out.len() + 1 + update.data.len();
        out.push(u8::try_from(end).expect("total was bounded"));
        out.extend_from_slice(update.data);
    }
    Ok(out)
}

/// Every capture-backed payload form sharing server packet `0x006a`.
///
/// BYOND multiplexes cache readiness, viewport state and stat-panel updates on
/// this outer selector. Keeping the discriminator here prevents callers from
/// guessing from payload length while still rejecting unobserved layouts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ViewportUpdate<'a> {
    /// Confirms that every advertised initialization resource was already in
    /// Dream Seeker's cache. This form is absent from otherwise identical
    /// cache-miss sessions and is not a generic viewport-ready message.
    CacheHitAcknowledgement,
    DeltaCode(u32),
    InitialIndex(u32),
    StatPanel(crate::ui::StatPanelUpdate<'a>),
    StatPanelDelta(crate::ui::StatPanelDelta<'a>),
    StatPanelRefresh(crate::ui::StatPanelRefresh<'a>),
    Unknown {
        selector: u8,
        payload: &'a [u8],
    },
}

/// Proven lifecycle role of a `0x006a` linear turf-index update. The fixed
/// subtype bytes distinguish initial installation from a later position
/// delta; they are not eye or perspective flags.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VisibilityIndexPhase {
    Initial,
    Delta,
}

pub const VIEWPORT_DELTA_INDEX_PROFILE: [u8; 3] = [8, 1, 1];
pub const VIEWPORT_INITIAL_INDEX_PROFILE: [u8; 3] = [9, 1, 3];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VisibilityIndexUpdate {
    pub phase: VisibilityIndexPhase,
    pub turf_index: u32,
}

impl VisibilityIndexUpdate {
    /// Exact three-byte receiver profile selecting this grammar. The two
    /// control bytes are intentionally not named as eye/perspective modes.
    pub const fn control_profile(self) -> [u8; 3] {
        match self.phase {
            VisibilityIndexPhase::Initial => VIEWPORT_INITIAL_INDEX_PROFILE,
            VisibilityIndexPhase::Delta => VIEWPORT_DELTA_INDEX_PROFILE,
        }
    }
}

impl ViewportUpdate<'_> {
    pub const fn visibility_index(&self) -> Option<VisibilityIndexUpdate> {
        match self {
            Self::DeltaCode(turf_index) => Some(VisibilityIndexUpdate {
                phase: VisibilityIndexPhase::Delta,
                turf_index: *turf_index,
            }),
            Self::InitialIndex(turf_index) => Some(VisibilityIndexUpdate {
                phase: VisibilityIndexPhase::Initial,
                turf_index: *turf_index,
            }),
            _ => None,
        }
    }

    /// Zero-based linear turf index carried by both proven visibility forms.
    pub const fn turf_index(&self) -> Option<u32> {
        match self {
            Self::DeltaCode(index) | Self::InitialIndex(index) => Some(*index),
            Self::CacheHitAcknowledgement
            | Self::StatPanel(_)
            | Self::StatPanelDelta(_)
            | Self::StatPanelRefresh(_)
            | Self::Unknown { .. } => None,
        }
    }

    pub const fn selector(&self) -> Option<u8> {
        match self {
            Self::CacheHitAcknowledgement => Some(4),
            Self::DeltaCode(_) => Some(8),
            Self::InitialIndex(_) => Some(9),
            Self::StatPanel(_) => Some(15),
            Self::StatPanelDelta(_) => Some(0),
            Self::StatPanelRefresh(_) => Some(6),
            Self::Unknown { selector, .. } => Some(*selector),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewLayoutPhase {
    BeforeClientSetup,
    Ready,
    Unknown([u16; 4]),
}

/// One axis of the pinned client's `0x003e` layout calculation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ViewAxisLayout {
    pub world_size: u16,
    pub outer_span: u16,
    pub padded_span: u16,
    pub view_size: u16,
    pub leading_overscan: u16,
    pub trailing_overscan: u16,
}

impl ViewAxisLayout {
    /// Core-view center expressed in the padded-span coordinate system.
    /// This is the exact receiver calculation `view_size / 2 + leading`.
    pub fn padded_center(self) -> Option<u16> {
        (self.view_size / 2).checked_add(self.leading_overscan)
    }

    /// Cells reserved outside the padded span. Captured target layouts use 8.
    pub const fn outer_extra(self) -> Option<u16> {
        self.outer_span.checked_sub(self.padded_span)
    }

    pub fn has_consistent_spans(self) -> bool {
        self.view_size
            .checked_add(self.leading_overscan)
            .and_then(|value| value.checked_add(self.trailing_overscan))
            == Some(self.padded_span)
            && self.padded_span.checked_add(8) == Some(self.outer_span)
    }
}

impl ViewLayout {
    pub const fn from_words(words: [u16; 12]) -> Self {
        Self {
            world_width: words[0],
            world_height: words[1],
            outer_span: [words[2], words[3]],
            padded_span: [words[4], words[5]],
            view_size: [words[6], words[7]],
            overscan: crate::wire::ViewOverscan {
                leading: [words[8], words[9]],
                trailing: [words[10], words[11]],
            },
        }
    }

    pub const fn phase(self) -> ViewLayoutPhase {
        let words = [
            self.overscan.leading[0],
            self.overscan.leading[1],
            self.overscan.trailing[0],
            self.overscan.trailing[1],
        ];
        match words {
            [1, 1, 1, 1] => ViewLayoutPhase::BeforeClientSetup,
            [2, 2, 2, 2] => ViewLayoutPhase::Ready,
            words => ViewLayoutPhase::Unknown(words),
        }
    }

    pub const fn horizontal(self) -> ViewAxisLayout {
        ViewAxisLayout {
            world_size: self.world_width,
            outer_span: self.outer_span[0],
            padded_span: self.padded_span[0],
            view_size: self.view_size[0],
            leading_overscan: self.overscan.leading[0],
            trailing_overscan: self.overscan.trailing[0],
        }
    }

    pub const fn vertical(self) -> ViewAxisLayout {
        ViewAxisLayout {
            world_size: self.world_height,
            outer_span: self.outer_span[1],
            padded_span: self.padded_span[1],
            view_size: self.view_size[1],
            leading_overscan: self.overscan.leading[1],
            trailing_overscan: self.overscan.trailing[1],
        }
    }

    /// Whether the independently varied span words match the captured
    /// pre/post-setup offsets for this view size.
    pub fn spans_match_phase(self) -> bool {
        self.horizontal().has_consistent_spans() && self.vertical().has_consistent_spans()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VisibilityStateError {
    MissingLayout,
    InvalidLayout,
    TurfIndexOutOfRange { index: u32, cells: usize },
}

/// Observable change between consecutive `0x003e` layouts. This deliberately
/// contains no eye or perspective field: isolated changes to those properties
/// did not emit this packet family.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ViewLayoutDelta {
    pub world_dimensions_changed: bool,
    pub view_size_changed: bool,
    pub derived_layout_changed: bool,
}

impl ViewLayoutDelta {
    pub fn between(previous: ViewLayout, current: ViewLayout) -> Self {
        Self {
            world_dimensions_changed: previous.world_width != current.world_width
                || previous.world_height != current.world_height,
            view_size_changed: previous.view_size != current.view_size,
            derived_layout_changed: previous.outer_span != current.outer_span
                || previous.padded_span != current.padded_span
                || previous.overscan.leading != current.overscan.leading
                || previous.overscan.trailing != current.overscan.trailing,
        }
    }

    pub const fn is_unchanged(self) -> bool {
        !self.world_dimensions_changed && !self.view_size_changed && !self.derived_layout_changed
    }
}

/// Applies the proven layout and linear-turf-index visibility messages while
/// keeping eye and perspective unassigned (their isolated changes emit no
/// `0x003e` packet).
#[derive(Debug, Clone)]
pub struct VisibilityState {
    z_levels: u16,
    layout: Option<ViewLayout>,
    turf_index: Option<u32>,
    index_phase: Option<VisibilityIndexPhase>,
    cache_confirmed: bool,
    stat_update_count: u64,
    last_unknown_selector: Option<u8>,
    layout_revision: u64,
    last_layout_delta: Option<ViewLayoutDelta>,
}

impl VisibilityState {
    pub const fn new(z_levels: u16) -> Self {
        Self {
            z_levels,
            layout: None,
            turf_index: None,
            index_phase: None,
            cache_confirmed: false,
            stat_update_count: 0,
            last_unknown_selector: None,
            layout_revision: 0,
            last_layout_delta: None,
        }
    }

    pub fn apply_layout(&mut self, layout: ViewLayout) -> Result<(), VisibilityStateError> {
        if layout.world_width == 0
            || layout.world_height == 0
            || self.z_levels == 0
            || !layout.spans_match_phase()
        {
            return Err(VisibilityStateError::InvalidLayout);
        }
        if let Some(index) = self.turf_index {
            let cells = usize::from(layout.world_width)
                .checked_mul(usize::from(layout.world_height))
                .and_then(|value| value.checked_mul(usize::from(self.z_levels)))
                .ok_or(VisibilityStateError::InvalidLayout)?;
            if index as usize >= cells {
                return Err(VisibilityStateError::TurfIndexOutOfRange { index, cells });
            }
        }
        let delta = self
            .layout
            .map(|previous| ViewLayoutDelta::between(previous, layout));
        if delta.is_none_or(|value| !value.is_unchanged()) {
            self.layout_revision = self.layout_revision.saturating_add(1);
        }
        self.last_layout_delta = delta;
        self.layout = Some(layout);
        Ok(())
    }

    pub fn apply_update(
        &mut self,
        update: &ViewportUpdate<'_>,
    ) -> Result<(), VisibilityStateError> {
        let Some(index_update) = update.visibility_index() else {
            match update {
                ViewportUpdate::CacheHitAcknowledgement => self.cache_confirmed = true,
                ViewportUpdate::StatPanel(_)
                | ViewportUpdate::StatPanelDelta(_)
                | ViewportUpdate::StatPanelRefresh(_) => self.stat_update_count += 1,
                ViewportUpdate::Unknown { selector, .. } => {
                    self.last_unknown_selector = Some(*selector)
                }
                _ => {}
            }
            return Ok(());
        };
        let index = index_update.turf_index;
        let layout = self.layout.ok_or(VisibilityStateError::MissingLayout)?;
        let cells = usize::from(layout.world_width)
            .checked_mul(usize::from(layout.world_height))
            .and_then(|value| value.checked_mul(usize::from(self.z_levels)))
            .ok_or(VisibilityStateError::InvalidLayout)?;
        if index as usize >= cells {
            return Err(VisibilityStateError::TurfIndexOutOfRange { index, cells });
        }
        self.turf_index = Some(index);
        self.index_phase = Some(index_update.phase);
        Ok(())
    }

    pub fn coordinates(&self) -> Option<[u16; 3]> {
        let layout = self.layout?;
        let mut index = self.turf_index? as usize;
        let width = usize::from(layout.world_width);
        let plane = width * usize::from(layout.world_height);
        let z = index / plane;
        index %= plane;
        let y = index / width;
        let x = index % width;
        Some([(x + 1) as u16, (y + 1) as u16, (z + 1) as u16])
    }

    pub const fn view_size(&self) -> Option<[u16; 2]> {
        match self.layout {
            Some(layout) => Some(layout.view_size),
            None => None,
        }
    }

    pub const fn index_phase(&self) -> Option<VisibilityIndexPhase> {
        self.index_phase
    }

    pub const fn layout(&self) -> Option<ViewLayout> {
        self.layout
    }

    pub const fn cache_confirmed(&self) -> bool {
        self.cache_confirmed
    }
    pub const fn stat_update_count(&self) -> u64 {
        self.stat_update_count
    }
    pub const fn last_unknown_selector(&self) -> Option<u8> {
        self.last_unknown_selector
    }
    pub const fn layout_revision(&self) -> u64 {
        self.layout_revision
    }
    pub const fn last_layout_delta(&self) -> Option<ViewLayoutDelta> {
        self.last_layout_delta
    }
}

/// Classify and strictly decode one observed `0x006a` payload.
pub fn decode_viewport_update(payload: &[u8]) -> Result<ViewportUpdate<'_>, DecodeError> {
    if payload == crate::resources::ALL_RESOURCES_CACHED_PAYLOAD {
        return Ok(ViewportUpdate::CacheHitAcknowledgement);
    }
    if payload.first() == Some(&4) {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    if payload.first() == Some(&8) {
        return crate::wire::decode_viewport_delta_code(payload).map(ViewportUpdate::DeltaCode);
    }
    if payload.first() == Some(&9) {
        return crate::wire::decode_viewport_initial_index(payload)
            .map(ViewportUpdate::InitialIndex);
    }
    if payload.starts_with(&[15, 1]) {
        return crate::wire::decode_stat_panel_update(payload).map(ViewportUpdate::StatPanel);
    }
    if payload.first() == Some(&0) {
        return crate::wire::decode_stat_panel_delta(payload).map(ViewportUpdate::StatPanelDelta);
    }
    if payload.first() == Some(&6) {
        return crate::wire::decode_stat_panel_refresh(payload)
            .map(ViewportUpdate::StatPanelRefresh);
    }
    let selector = *payload
        .first()
        .ok_or(DecodeError::InvalidInitializationPacket)?;
    Ok(ViewportUpdate::Unknown { selector, payload })
}

/// Encode any typed, observed `0x006a` form.
pub fn encode_viewport_update_payload(value: &ViewportUpdate<'_>) -> Result<Vec<u8>, WireError> {
    Ok(match value {
        ViewportUpdate::CacheHitAcknowledgement => {
            crate::resources::ALL_RESOURCES_CACHED_PAYLOAD.to_vec()
        }
        ViewportUpdate::DeltaCode(code) => encode_viewport_delta_code_payload(*code).to_vec(),
        ViewportUpdate::InitialIndex(index) => {
            encode_viewport_initial_index_payload(*index).to_vec()
        }
        ViewportUpdate::StatPanel(update) => crate::ui::encode_stat_panel_update_payload(update)?,
        ViewportUpdate::StatPanelDelta(update) => {
            crate::ui::encode_stat_panel_delta_payload(update)?
        }
        ViewportUpdate::StatPanelRefresh(update) => {
            crate::ui::encode_stat_panel_refresh_payload(update)?
        }
        ViewportUpdate::Unknown { selector, payload } => {
            if payload.first() != Some(selector) || matches!(*selector, 0 | 4 | 6 | 8 | 9 | 15) {
                return Err(WireError::InvalidValue {
                    offset: 0,
                    field: "viewport selector",
                });
            }
            payload.to_vec()
        }
    })
}

/// Capture-backed bits in the icon appearance optional-field mask.
///
/// The low byte's high bit both establishes the extended-mask encoding and is
/// present in captures carrying positioning/extended fields. Unknown bits are
/// deliberately preserved by [`AppearanceOptionalMask::raw`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AppearanceOptionalMask {
    raw: u32,
}

impl AppearanceIconSections<'_> {
    /// The pinned client treats `0xffff` as the no-icon sentinel. Other
    /// values index the session's ordered resource table.
    pub const fn icon_resource_index(&self) -> Option<u32> {
        if self.icon_resource_index == 0xffff {
            None
        } else {
            Some(self.icon_resource_index)
        }
    }
}

impl<'a> AppearanceDescription<'a> {
    /// Decode the validated core's fixed semantic fields.
    pub fn core(&self) -> Result<AppearanceCore<'a>, crate::transport::DecodeError> {
        decode_appearance_core(self.core_data)
    }

    /// Decode all optional records, including bounded filter sequences.
    pub fn optional_fields(
        &self,
    ) -> Result<Vec<AppearanceOptionalField<'a>>, crate::transport::DecodeError> {
        let (_, mask_offset, _) = crate::wire::locate_appearance_core_tail(self.core_data)?;
        decode_appearance_optional_fields_at(self.core_data, mask_offset)
    }

    /// Resolve the no-icon sentinel without losing the original wire value.
    pub const fn icon_resource_index(&self) -> Option<u32> {
        if self.icon_resource_index == 0xffff {
            None
        } else {
            Some(self.icon_resource_index)
        }
    }
}

impl AppearanceCore<'_> {
    /// BYOND's packed opacity bit. This is independent of the RGBA alpha byte.
    pub const OPACITY_FLAG: u32 = 0x0001;
    /// BYOND's packed density bit.
    pub const DENSITY_FLAG: u32 = 0x0002;
    /// Three-bit luminosity/lighting field recovered from `GetMapPopLighting`.
    pub const LUMINOSITY_MASK: u32 = 0x0038;
    /// Female gender marker observed in the single-property compiler probe.
    pub const FEMALE_GENDER_FLAG: u32 = 0x0080;
    /// Two-bit mouse-opacity field recovered from `GetCidMouseOpacity`.
    pub const MOUSE_OPACITY_MASK: u32 = 0x3000;

    pub const fn is_opaque(&self) -> bool {
        self.raw_flags & Self::OPACITY_FLAG != 0
    }

    pub const fn is_dense(&self) -> bool {
        self.raw_flags & Self::DENSITY_FLAG != 0
    }

    pub const fn luminosity(&self) -> u8 {
        ((self.raw_flags & Self::LUMINOSITY_MASK) >> 3) as u8
    }

    /// Returns the exact public `mouse_opacity` value produced by the pinned
    /// client's packed-field accessor: `(stored + 1) & 3`.
    pub const fn mouse_opacity(&self) -> u8 {
        ((((self.raw_flags & Self::MOUSE_OPACITY_MASK) >> 12) + 1) & 3) as u8
    }

    pub const fn has_female_gender_flag(&self) -> bool {
        self.raw_flags & Self::FEMALE_GENDER_FLAG != 0
    }
}

impl AppearanceOptionalMask {
    pub const INFRA_LUMINOSITY: u32 = 0x0001;
    pub const LUMINOSITY: u32 = 0x0002;
    pub const INVISIBILITY: u32 = 0x0004;
    pub const PIXEL_POSITION: u32 = 0x0008;
    pub const GLIDE_SIZE: u32 = 0x0010;
    pub const TRANSFORM: u32 = 0x0020;
    pub const COLOR_ALPHA: u32 = 0x0040;
    pub const EXTENDED_ENCODING: u32 = 0x0080;
    pub const BLEND_MODE: u32 = 0x0100;
    pub const FILTERS: u32 = 0x0800;
    pub const RENDER_STRINGS: u32 = 0x1000;
    pub const PIXEL_STEP_SIZE: u32 = 0x2000;
    pub const EXTENDED_APPEARANCE_FLAGS: u32 = 0x4000;
    pub const MAPTEXT_SIZE: u32 = 0x8000;
    pub const PLANE: u32 = 0x0200;

    pub const fn from_raw(raw: u32) -> Self {
        Self { raw }
    }

    pub const fn raw(self) -> u32 {
        self.raw
    }

    pub const fn contains(self, bits: u32) -> bool {
        self.raw & bits == bits
    }

    /// Number of bytes occupied by the mask itself on the wire.
    pub const fn encoded_len(self) -> usize {
        if self.raw & Self::EXTENDED_ENCODING != 0 {
            4
        } else {
            1
        }
    }
}

/// One losslessly borrowed optional appearance field, in client read order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AppearanceOptionalField<'a> {
    pub bit: u32,
    pub encoded: &'a [u8],
}

/// High dword ORed into the pinned client's packed 64-bit appearance flags.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AppearanceExtendedFlags {
    raw: u32,
}

impl AppearanceExtendedFlags {
    /// `TILE_MOVER` is appearance-flags bit 11, stored at packed bit 32.
    pub const TILE_MOVER: u32 = 0x0000_0001;

    pub const fn from_raw(raw: u32) -> Self {
        Self { raw }
    }

    pub const fn raw(self) -> u32 {
        self.raw
    }

    pub const fn tile_mover(self) -> bool {
        self.raw & Self::TILE_MOVER != 0
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum AppearanceOptionalSemantic<'a> {
    InfraLuminosity(i8),
    Luminosity(u8),
    Invisibility(u8),
    PixelPosition {
        pixel_x: i16,
        pixel_y: i16,
        pixel_w: i16,
        pixel_z: i16,
    },
    GlideSize(f32),
    Transform([f32; 6]),
    ColorAlpha([u8; 4]),
    BlendMode(u8),
    Plane(i16),
    RenderStrings {
        source: &'a str,
        target: &'a str,
    },
    PixelStepSize(u16),
    ExtendedAppearanceFlags(AppearanceExtendedFlags),
    MaptextSize {
        width: i16,
        height: i16,
    },
    Raw {
        bit: u32,
        encoded: &'a [u8],
    },
}

impl<'a> AppearanceOptionalField<'a> {
    pub fn semantic(self) -> Result<AppearanceOptionalSemantic<'a>, crate::transport::DecodeError> {
        let invalid = || crate::transport::DecodeError::InvalidInitializationPacket;
        Ok(match self.bit {
            AppearanceOptionalMask::INFRA_LUMINOSITY if self.encoded.len() == 1 => {
                AppearanceOptionalSemantic::InfraLuminosity(self.encoded[0] as i8)
            }
            AppearanceOptionalMask::LUMINOSITY if self.encoded.len() == 1 => {
                AppearanceOptionalSemantic::Luminosity(self.encoded[0])
            }
            AppearanceOptionalMask::INVISIBILITY if self.encoded.len() == 1 => {
                AppearanceOptionalSemantic::Invisibility(self.encoded[0])
            }
            AppearanceOptionalMask::PIXEL_POSITION if self.encoded.len() == 8 => {
                let word = |offset| {
                    i16::from_le_bytes(
                        self.encoded[offset..offset + 2]
                            .try_into()
                            .expect("length checked"),
                    )
                };
                AppearanceOptionalSemantic::PixelPosition {
                    pixel_x: word(0),
                    pixel_y: word(2),
                    pixel_w: word(4),
                    pixel_z: word(6),
                }
            }
            AppearanceOptionalMask::GLIDE_SIZE if self.encoded.len() == 4 => {
                AppearanceOptionalSemantic::GlideSize(f32::from_le_bytes(
                    self.encoded.try_into().expect("length checked"),
                ))
            }
            AppearanceOptionalMask::TRANSFORM if self.encoded.len() == 24 => {
                let mut matrix = [0.0; 6];
                for (index, value) in matrix.iter_mut().enumerate() {
                    let offset = index * 4;
                    *value = f32::from_le_bytes(
                        self.encoded[offset..offset + 4]
                            .try_into()
                            .expect("length checked"),
                    );
                }
                AppearanceOptionalSemantic::Transform(matrix)
            }
            AppearanceOptionalMask::COLOR_ALPHA if self.encoded.len() == 4 => {
                AppearanceOptionalSemantic::ColorAlpha(
                    self.encoded.try_into().expect("length checked"),
                )
            }
            AppearanceOptionalMask::BLEND_MODE if self.encoded.len() == 1 => {
                AppearanceOptionalSemantic::BlendMode(self.encoded[0])
            }
            AppearanceOptionalMask::PLANE if self.encoded.len() == 2 => {
                AppearanceOptionalSemantic::Plane(i16::from_le_bytes(
                    self.encoded.try_into().expect("length checked"),
                ))
            }
            AppearanceOptionalMask::RENDER_STRINGS => {
                let first_end = self
                    .encoded
                    .iter()
                    .position(|&byte| byte == 0)
                    .ok_or_else(invalid)?;
                let second_start = first_end + 1;
                let second_end = self.encoded[second_start..]
                    .iter()
                    .position(|&byte| byte == 0)
                    .ok_or_else(invalid)?
                    + second_start;
                if second_end + 1 != self.encoded.len() {
                    return Err(invalid());
                }
                AppearanceOptionalSemantic::RenderStrings {
                    source: std::str::from_utf8(&self.encoded[..first_end])
                        .map_err(|_| invalid())?,
                    target: std::str::from_utf8(&self.encoded[second_start..second_end])
                        .map_err(|_| invalid())?,
                }
            }
            AppearanceOptionalMask::PIXEL_STEP_SIZE if self.encoded.len() == 2 => {
                AppearanceOptionalSemantic::PixelStepSize(u16::from_le_bytes(
                    self.encoded.try_into().expect("length checked"),
                ))
            }
            AppearanceOptionalMask::EXTENDED_APPEARANCE_FLAGS if self.encoded.len() == 4 => {
                AppearanceOptionalSemantic::ExtendedAppearanceFlags(
                    AppearanceExtendedFlags::from_raw(u32::from_le_bytes(
                        self.encoded.try_into().expect("length checked"),
                    )),
                )
            }
            AppearanceOptionalMask::MAPTEXT_SIZE if self.encoded.len() == 4 => {
                AppearanceOptionalSemantic::MaptextSize {
                    width: i16::from_le_bytes(
                        self.encoded[..2].try_into().expect("length checked"),
                    ),
                    height: i16::from_le_bytes(
                        self.encoded[2..].try_into().expect("length checked"),
                    ),
                }
            }
            _ => AppearanceOptionalSemantic::Raw {
                bit: self.bit,
                encoded: self.encoded,
            },
        })
    }
}

pub const fn encode_pixel_position(
    pixel_x: i16,
    pixel_y: i16,
    pixel_w: i16,
    pixel_z: i16,
) -> [u8; 8] {
    let [x0, x1] = pixel_x.to_le_bytes();
    let [y0, y1] = pixel_y.to_le_bytes();
    let [w0, w1] = pixel_w.to_le_bytes();
    let [z0, z1] = pixel_z.to_le_bytes();
    [x0, x1, y0, y1, w0, w1, z0, z1]
}

pub fn encode_render_strings(source: &str, target: &str) -> Result<Vec<u8>, WireError> {
    if source.as_bytes().contains(&0) || target.as_bytes().contains(&0) {
        return Err(WireError::InteriorNul { offset: 0 });
    }
    let mut encoded = Vec::with_capacity(source.len() + target.len() + 2);
    encoded.extend_from_slice(source.as_bytes());
    encoded.push(0);
    encoded.extend_from_slice(target.as_bytes());
    encoded.push(0);
    Ok(encoded)
}

/// Decode fixed-width optional fields in the exact pinned-client order.
///
/// Filter records (`0x0800`) use the bounded, type-aware sequence decoder;
/// later optional fields retain their own exact boundaries and wire order.
pub fn decode_appearance_optional_fields(
    core_data: &[u8],
) -> Result<Vec<AppearanceOptionalField<'_>>, crate::transport::DecodeError> {
    decode_appearance_optional_fields_at(core_data, 34)
}

pub(crate) fn decode_appearance_optional_fields_at(
    core_data: &[u8],
    mask_offset: usize,
) -> Result<Vec<AppearanceOptionalField<'_>>, crate::transport::DecodeError> {
    let low = *core_data
        .get(mask_offset)
        .ok_or(crate::transport::DecodeError::InvalidInitializationPacket)?;
    let raw = if low & 0x80 == 0 {
        u32::from(low)
    } else {
        u32::from_le_bytes(
            core_data
                .get(mask_offset..mask_offset + 4)
                .ok_or(crate::transport::DecodeError::InvalidInitializationPacket)?
                .try_into()
                .expect("length checked"),
        )
    };
    let mask = AppearanceOptionalMask::from_raw(raw);
    let mut offset = mask_offset + mask.encoded_len();
    let mut fields = Vec::new();
    for (bit, len) in [
        (0x0001, 1),
        (0x0002, 1),
        (0x0004, 1),
        (0x0008, 8),
        (0x0010, 4),
        (0x0020, 24),
        (0x0040, 4),
        (0x0100, 1),
        (0x0200, 2),
        (0x0400, 80),
    ] {
        if mask.contains(bit) {
            let end = offset
                .checked_add(len)
                .ok_or(crate::transport::DecodeError::InvalidInitializationPacket)?;
            let encoded = core_data
                .get(offset..end)
                .ok_or(crate::transport::DecodeError::InvalidInitializationPacket)?;
            fields.push(AppearanceOptionalField { bit, encoded });
            offset = end;
        }
    }
    if mask.contains(AppearanceOptionalMask::FILTERS) {
        let sequence = decode_icon_filter_sequence(&core_data[offset..])?;
        fields.push(AppearanceOptionalField {
            bit: 0x0800,
            encoded: sequence.encoded,
        });
        offset += sequence.encoded.len();
    }
    for bit in [0x1000, 0x2000, 0x4000, 0x8000] {
        if !mask.contains(bit) {
            continue;
        }
        let end = match bit {
            0x1000 => {
                let first = core_data[offset..]
                    .iter()
                    .position(|&b| b == 0)
                    .ok_or(crate::transport::DecodeError::InvalidInitializationPacket)?
                    + offset
                    + 1;
                core_data[first..]
                    .iter()
                    .position(|&b| b == 0)
                    .ok_or(crate::transport::DecodeError::InvalidInitializationPacket)?
                    + first
                    + 1
            }
            0x2000 => offset + 2,
            0x4000 => offset + 4,
            0x8000 => offset + 4,
            _ => unreachable!(),
        };
        let encoded = core_data
            .get(offset..end)
            .ok_or(crate::transport::DecodeError::InvalidInitializationPacket)?;
        fields.push(AppearanceOptionalField { bit, encoded });
        offset = end;
    }
    if offset != core_data.len() {
        return Err(crate::transport::DecodeError::InvalidInitializationPacket);
    }
    Ok(fields)
}

/// Re-encode a decoded optional mask and its lossless field records.
pub fn encode_appearance_optional_fields(
    mask: AppearanceOptionalMask,
    fields: &[AppearanceOptionalField<'_>],
) -> Result<Vec<u8>, WireError> {
    let mut encoded = Vec::new();
    if mask.encoded_len() == 1 {
        encoded.push(mask.raw() as u8);
    } else {
        encoded.extend_from_slice(&mask.raw().to_le_bytes());
    }
    let expected: Vec<u32> = [
        0x0001, 0x0002, 0x0004, 0x0008, 0x0010, 0x0020, 0x0040, 0x0100, 0x0200, 0x0400, 0x0800,
        0x1000, 0x2000, 0x4000, 0x8000,
    ]
    .into_iter()
    .filter(|bit| mask.contains(*bit))
    .collect();
    if fields.len() != expected.len()
        || fields
            .iter()
            .zip(expected)
            .any(|(field, bit)| field.bit != bit)
    {
        return Err(WireError::InvalidValue {
            offset: 0,
            field: "appearance optional fields",
        });
    }
    for field in fields {
        encoded.extend_from_slice(field.encoded);
    }
    Ok(encoded)
}

/// Decode the bounded optional mask at fixed icon-core offset 34.
pub fn decode_appearance_optional_mask(
    core_data: &[u8],
) -> Result<AppearanceOptionalMask, crate::transport::DecodeError> {
    decode_icon_appearance_optional_mask(core_data).map(AppearanceOptionalMask::from_raw)
}

/// Maximum number of map cells accepted by [`WorldStreamState::new`].
///
/// This keeps context-dependent area decoding from allocating or iterating an
/// attacker-controlled `maxx * maxy * maxz` value without an application-set
/// bound.
pub const DEFAULT_MAX_WORLD_CELLS: usize = 16 * 1024 * 1024;

/// Proven state effect of one `0x0007` packet. The target remains connection-
/// implicit because captures do not expose a stable atom reference for every
/// form.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MapStateDelta {
    Initialization,
    AppearanceChanged {
        wire_reference: u16,
        appearance_id: u32,
    },
    SpatialChanged {
        x_minus_one: u16,
        y_minus_one: u16,
    },
    SpatialAndAppearanceChanged {
        x_minus_one: u16,
        y_minus_one: u16,
        appearance_id: u32,
    },
    Detached,
    WorldUpdated {
        section_counts: [usize; 10],
    },
    ContainerRelocated {
        source: ContainerRelocationSource,
        container_slot: u32,
        x_minus_one: u16,
        y_minus_one: u16,
    },
    VisibilityChanged {
        added: bool,
    },
    AtomLifecycleApplied {
        form: AtomLifecycleForm,
    },
    Unknown {
        discriminator: u8,
    },
}

/// A decoded, context-dependent `0x0008` lifecycle operation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AtomLifecycle {
    /// Initial world bootstrap. These records establish atom references but
    /// use a distinct opaque field layout from ordinary creation records.
    Initialized(Vec<u16>),
    Created(Vec<AtomState>),
    Removed(Vec<AtomRemoval>),
    AppearanceChanged {
        reference: u16,
        appearance_id: u32,
    },
    Moved {
        reference: u16,
        x: u16,
        y: u16,
    },
    DirectionChanged {
        reference: u16,
        direction: u8,
        appearance_id: u32,
    },
    MovedAndDirectionChanged {
        reference: u16,
        x: u16,
        y: u16,
        direction: u8,
        appearance_id: u32,
    },
    /// Bounded payload which does not collide with any of the six proven
    /// grammars. It is retained by packet dispatch but has no proven state
    /// effect.
    Unknown {
        discriminator: Option<u8>,
        length: usize,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AtomState {
    pub slot: u32,
    pub reference: u16,
    /// One-based world coordinate.
    pub x: u16,
    /// One-based world coordinate.
    pub y: u16,
    pub direction: u8,
    pub appearance_id: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AtomRemoval {
    pub slot: u32,
    pub reference: u16,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WorldStateError {
    Wire(DecodeError),
    InvalidDimensions,
    WorldTooLarge {
        cells: usize,
        maximum: usize,
    },
    CoordinateOverflow,
    DuplicateAtom(u16),
    DuplicateAtomSlot(u32),
    UnknownContainerSlot(u32),
    MapRelocationSourceMismatch {
        expected: ContainerRelocationSource,
        actual: ImplicitMapLocation,
    },
    UnknownAtom(u16),
    AtomSlotMismatch {
        reference: u16,
        expected: u32,
        actual: u32,
    },
    UnknownAppearance(u32),
    InvalidInitialAtomRecord {
        index: usize,
    },
    IncompleteAtomState(u16),
}

/// Proven location class of the connection-implicit map target. Container
/// coordinates describe the destination container's map position; the wire
/// does not expose a separate child coordinate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImplicitMapLocation {
    /// No capture-backed update has established the source class yet.
    Unknown,
    Turf {
        x_minus_one: u16,
        y_minus_one: u16,
    },
    Detached,
    Container {
        slot: u32,
        x_minus_one: u16,
        y_minus_one: u16,
    },
}

impl From<DecodeError> for WorldStateError {
    fn from(value: DecodeError) -> Self {
        Self::Wire(value)
    }
}

/// Stateful decoder for packets whose grammar depends on negotiated world
/// dimensions or on previously introduced atom/appearance identifiers.
///
/// Generic packet dispatch intentionally leaves these packet families opaque;
/// callers feed their payloads here after ordering them on one connection.
#[derive(Debug, Clone)]
pub struct WorldStreamState {
    dimensions: [u16; 3],
    tile_count: usize,
    appearances: HashSet<u32>,
    atoms: HashMap<u16, AtomState>,
    initialized_atoms: HashMap<u16, u32>,
    turf_appearances: Vec<u32>,
    area_instances: Vec<u32>,
    implicit_map_position: Option<[u16; 2]>,
    implicit_map_location: ImplicitMapLocation,
    implicit_map_appearance: Option<u32>,
    last_map_delta: Option<MapStateDelta>,
    client_mob_appearance: Option<u32>,
    assigned_atom_appearances: HashMap<u32, u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppearanceAssignmentOutcome {
    Applied { target_index: u32 },
}

impl WorldStreamState {
    pub fn new(dimensions: [u16; 3], maximum_cells: usize) -> Result<Self, WorldStateError> {
        if dimensions.contains(&0) {
            return Err(WorldStateError::InvalidDimensions);
        }
        let tile_count = dimensions.into_iter().try_fold(1usize, |total, axis| {
            total
                .checked_mul(usize::from(axis))
                .ok_or(WorldStateError::WorldTooLarge {
                    cells: usize::MAX,
                    maximum: maximum_cells,
                })
        })?;
        if tile_count > maximum_cells {
            return Err(WorldStateError::WorldTooLarge {
                cells: tile_count,
                maximum: maximum_cells,
            });
        }
        Ok(Self {
            dimensions,
            tile_count,
            appearances: HashSet::new(),
            atoms: HashMap::new(),
            initialized_atoms: HashMap::new(),
            turf_appearances: Vec::new(),
            area_instances: Vec::new(),
            implicit_map_position: None,
            implicit_map_location: ImplicitMapLocation::Unknown,
            implicit_map_appearance: None,
            last_map_delta: None,
            client_mob_appearance: None,
            assigned_atom_appearances: HashMap::new(),
        })
    }

    pub fn with_default_limit(dimensions: [u16; 3]) -> Result<Self, WorldStateError> {
        Self::new(dimensions, DEFAULT_MAX_WORLD_CELLS)
    }

    pub const fn dimensions(&self) -> [u16; 3] {
        self.dimensions
    }
    pub const fn tile_count(&self) -> usize {
        self.tile_count
    }
    pub fn atom(&self, reference: u16) -> Option<&AtomState> {
        self.atoms.get(&reference)
    }
    /// Whether a reference has been introduced, including bootstrap records
    /// whose remaining state fields are not yet semantically decoded.
    pub fn has_atom(&self, reference: u16) -> bool {
        self.atoms.contains_key(&reference) || self.initialized_atoms.contains_key(&reference)
    }
    /// Iterate every atom reference currently owned by this lifecycle state.
    pub fn atom_references(&self) -> impl Iterator<Item = u16> + '_ {
        self.atoms
            .keys()
            .chain(self.initialized_atoms.keys())
            .copied()
    }

    /// Stock client table-B entries populated by `0x0008`: the lifecycle
    /// `slot` is the table index and the repeated `reference` word is the
    /// generation checked by `ValueToCid`.
    pub fn client_cid_table_b_slots(&self) -> impl Iterator<Item = (u32, u16)> + '_ {
        self.atoms
            .values()
            .map(|atom| (atom.slot, atom.reference))
            .chain(
                self.initialized_atoms
                    .iter()
                    .map(|(generation, slot)| (*slot, *generation)),
            )
    }
    pub fn has_appearance(&self, id: u32) -> bool {
        self.appearances.contains(&id)
    }

    pub const fn client_mob_appearance(&self) -> Option<u32> {
        self.client_mob_appearance
    }

    pub fn assigned_atom_appearance(&self, target_index: u32) -> Option<u32> {
        self.assigned_atom_appearances.get(&target_index).copied()
    }

    pub fn apply_appearance_assignment(
        &mut self,
        assignment: AppearanceAssignment,
    ) -> Result<AppearanceAssignmentOutcome, WorldStateError> {
        let appearance_id = u32::from(assignment.effective_appearance_id());
        self.require_appearance(appearance_id)?;
        let target_index = match assignment.target {
            AppearanceAssignmentTarget::ClientMob => 0,
            AppearanceAssignmentTarget::AtomTableIndex(index) => index,
        };
        self.assigned_atom_appearances
            .insert(target_index, appearance_id);
        if target_index == 0 {
            self.client_mob_appearance = Some(appearance_id);
        }
        Ok(AppearanceAssignmentOutcome::Applied { target_index })
    }

    fn has_atom_slot(&self, slot: u32) -> bool {
        self.atoms.values().any(|atom| atom.slot == slot)
            || self.initialized_atoms.values().any(|value| *value == slot)
    }

    /// Validate state dependencies carried by a typed `0x0007` update.
    /// Spatial coordinates target the connection's implicit eye/mob and do
    /// not expose a stable atom reference, so they are intentionally not
    /// applied to the explicit atom table.
    pub fn validate_map_update(
        &self,
        update: &MapUpdatePayload<'_>,
    ) -> Result<(), WorldStateError> {
        if let MapUpdatePayload::AtomLifecycle(value) = update {
            let mut candidate = self.clone();
            let raw = encode_atom_lifecycle_payload(*value)?;
            candidate.apply_atom_lifecycle(&raw)?;
            Ok(())
        } else {
            self.map_delta(update).map(|_| ())
        }
    }

    pub fn apply_map_update(
        &mut self,
        update: &MapUpdatePayload<'_>,
    ) -> Result<MapStateDelta, WorldStateError> {
        if let MapUpdatePayload::AtomLifecycle(value) = update {
            let raw = encode_atom_lifecycle_payload(*value)?;
            let mut candidate = self.clone();
            candidate.apply_atom_lifecycle(&raw)?;
            let delta = MapStateDelta::AtomLifecycleApplied { form: value.form() };
            candidate.last_map_delta = Some(delta);
            *self = candidate;
            return Ok(delta);
        }
        let delta = self.map_delta(update)?;
        match delta {
            MapStateDelta::AppearanceChanged { appearance_id, .. } => {
                self.implicit_map_appearance = Some(appearance_id);
            }
            MapStateDelta::SpatialChanged {
                x_minus_one,
                y_minus_one,
            } => {
                self.implicit_map_position = Some([x_minus_one, y_minus_one]);
                self.implicit_map_location = ImplicitMapLocation::Turf {
                    x_minus_one,
                    y_minus_one,
                };
            }
            MapStateDelta::SpatialAndAppearanceChanged {
                x_minus_one,
                y_minus_one,
                appearance_id,
            } => {
                self.implicit_map_position = Some([x_minus_one, y_minus_one]);
                self.implicit_map_appearance = Some(appearance_id);
                self.implicit_map_location = ImplicitMapLocation::Turf {
                    x_minus_one,
                    y_minus_one,
                };
            }
            MapStateDelta::Detached => {
                self.implicit_map_position = None;
                self.implicit_map_location = ImplicitMapLocation::Detached;
            }
            MapStateDelta::WorldUpdated { .. } => {}
            MapStateDelta::ContainerRelocated {
                container_slot,
                x_minus_one,
                y_minus_one,
                ..
            } => {
                self.implicit_map_position = Some([x_minus_one, y_minus_one]);
                self.implicit_map_location = ImplicitMapLocation::Container {
                    slot: container_slot,
                    x_minus_one,
                    y_minus_one,
                };
            }
            MapStateDelta::Initialization
            | MapStateDelta::VisibilityChanged { .. }
            | MapStateDelta::AtomLifecycleApplied { .. }
            | MapStateDelta::Unknown { .. } => {}
        }
        self.last_map_delta = Some(delta);
        Ok(delta)
    }

    pub const fn implicit_map_position(&self) -> Option<[u16; 2]> {
        self.implicit_map_position
    }

    pub const fn implicit_map_location(&self) -> ImplicitMapLocation {
        self.implicit_map_location
    }

    pub const fn implicit_map_appearance(&self) -> Option<u32> {
        self.implicit_map_appearance
    }

    pub const fn last_map_delta(&self) -> Option<MapStateDelta> {
        self.last_map_delta
    }

    fn map_delta(&self, update: &MapUpdatePayload<'_>) -> Result<MapStateDelta, WorldStateError> {
        let coordinates = |value: SpatialUpdateCoordinates| {
            if value.x_minus_one >= self.dimensions[0] || value.y_minus_one >= self.dimensions[1] {
                Err(WorldStateError::CoordinateOverflow)
            } else {
                Ok((value.x_minus_one, value.y_minus_one))
            }
        };
        Ok(match update {
            MapUpdatePayload::Initialization(_) => MapStateDelta::Initialization,
            MapUpdatePayload::AppearanceChange { fields, .. } => {
                self.require_appearance(fields.appearance_id)?;
                MapStateDelta::AppearanceChanged {
                    wire_reference: fields.reference,
                    appearance_id: fields.appearance_id,
                }
            }
            MapUpdatePayload::SpatialChange {
                coordinates: value, ..
            } => {
                let (x_minus_one, y_minus_one) = coordinates(*value)?;
                MapStateDelta::SpatialChanged {
                    x_minus_one,
                    y_minus_one,
                }
            }
            MapUpdatePayload::SpatialAndAppearanceChange {
                coordinates: value,
                appearance_id,
                ..
            } => {
                self.require_appearance(*appearance_id)?;
                let (x_minus_one, y_minus_one) = coordinates(*value)?;
                MapStateDelta::SpatialAndAppearanceChanged {
                    x_minus_one,
                    y_minus_one,
                    appearance_id: *appearance_id,
                }
            }
            MapUpdatePayload::Detach(_) => MapStateDelta::Detached,
            MapUpdatePayload::WorldUpdate { update, .. } => MapStateDelta::WorldUpdated {
                section_counts: [
                    update.sections.section_1.len(),
                    update.sections.section_2.len(),
                    update.sections.section_3.len(),
                    update.sections.section_4.len(),
                    update.sections.section_5.len(),
                    update.sections.section_6.len(),
                    update.sections.section_7.len(),
                    update.sections.section_8.len(),
                    update.sections.section_9.len(),
                    update.sections.section_10.len(),
                ],
            },
            MapUpdatePayload::ContainerRelocation { fields, .. } => {
                if !self.has_atom_slot(fields.container_slot) {
                    return Err(WorldStateError::UnknownContainerSlot(fields.container_slot));
                }
                let (x_minus_one, y_minus_one) = coordinates(fields.coordinates)?;
                let source_matches = match (
                    fields.source,
                    fields.source_container_slot,
                    self.implicit_map_location,
                ) {
                    (_, _, ImplicitMapLocation::Unknown)
                    | (ContainerRelocationSource::Detached, None, ImplicitMapLocation::Detached)
                    | (ContainerRelocationSource::Turf, None, ImplicitMapLocation::Turf { .. }) => {
                        true
                    }
                    (
                        ContainerRelocationSource::Container,
                        Some(source_slot),
                        ImplicitMapLocation::Container { slot, .. },
                    ) => source_slot == slot,
                    _ => false,
                };
                if !source_matches {
                    return Err(WorldStateError::MapRelocationSourceMismatch {
                        expected: fields.source,
                        actual: self.implicit_map_location,
                    });
                }
                MapStateDelta::ContainerRelocated {
                    source: fields.source,
                    container_slot: fields.container_slot,
                    x_minus_one,
                    y_minus_one,
                }
            }
            MapUpdatePayload::VisibilityChange { added, .. } => {
                MapStateDelta::VisibilityChanged { added: *added }
            }
            MapUpdatePayload::AtomLifecycle(_) => unreachable!("handled transactionally"),
            MapUpdatePayload::Unknown { discriminator, .. } => MapStateDelta::Unknown {
                discriminator: *discriminator,
            },
        })
    }

    /// Register and validate a `0x0026` appearance description.
    pub fn register_appearance(&mut self, payload: &[u8]) -> Result<u32, WorldStateError> {
        let description = decode_appearance_description(payload)?;
        self.appearances.insert(description.appearance_id);
        Ok(description.appearance_id)
    }

    /// Decode `0x0020` using the map cell count established by this state.
    pub fn decode_area(&self, payload: &[u8]) -> Result<AreaComposition, WorldStateError> {
        Ok(decode_area_composition(payload, self.tile_count)?)
    }

    pub fn validate_area(&self, value: &AreaComposition) -> Result<(), WorldStateError> {
        Ok(validate_area_composition_tiles(value, self.tile_count)?)
    }

    pub fn turf_appearances(&self) -> &[u32] {
        &self.turf_appearances
    }

    pub fn area_instances(&self) -> &[u32] {
        &self.area_instances
    }

    pub fn apply_turf_stream(&mut self, payload: &[u8]) -> Result<Vec<u32>, WorldStateError> {
        let operations = decode_tile_appearance_operations(payload)?;
        let expanded = expand_tile_appearance_operations(&operations, self.tile_count)?;
        self.turf_appearances = expanded.clone();
        Ok(expanded)
    }

    pub fn apply_area(&mut self, value: &AreaComposition) -> Result<Vec<u32>, WorldStateError> {
        let expanded = expand_area_composition_instances(value, self.tile_count)?;
        let mut mappings = HashMap::with_capacity(value.mappings.len());
        for mapping in &value.mappings {
            if mappings
                .insert(mapping.instance_id, mapping.appearance_id)
                .is_some()
            {
                return Err(DecodeError::InvalidInitializationPacket.into());
            }
        }
        if expanded.iter().any(|id| !mappings.contains_key(id)) {
            return Err(DecodeError::InvalidInitializationPacket.into());
        }
        self.area_instances = expanded.clone();
        Ok(expanded)
    }

    /// Convert a zero-based linear turf index into one-based `(x, y, z)`.
    pub fn coordinates_for_index(&self, index: u32) -> Option<[u16; 3]> {
        let mut index = usize::try_from(index).ok()?;
        if index >= self.tile_count {
            return None;
        }
        let width = usize::from(self.dimensions[0]);
        let height = usize::from(self.dimensions[1]);
        let plane = width.checked_mul(height)?;
        let z = index / plane;
        index %= plane;
        let y = index / width;
        let x = index % width;
        Some([
            u16::try_from(x + 1).ok()?,
            u16::try_from(y + 1).ok()?,
            u16::try_from(z + 1).ok()?,
        ])
    }

    /// Decode and apply one capture-backed `0x0008` form transactionally.
    pub fn apply_atom_lifecycle(
        &mut self,
        payload: &[u8],
    ) -> Result<AtomLifecycle, WorldStateError> {
        let operation = self.decode_atom_lifecycle(payload)?;
        match &operation {
            AtomLifecycle::Initialized(references) => {
                self.initialized_atoms.extend(
                    references
                        .iter()
                        .enumerate()
                        .map(|(slot, reference)| (*reference, slot as u32)),
                );
            }
            AtomLifecycle::Created(atoms) => {
                for atom in atoms {
                    self.atoms.insert(atom.reference, *atom);
                }
            }
            AtomLifecycle::Removed(records) => {
                for record in records {
                    self.atoms.remove(&record.reference);
                    self.initialized_atoms.remove(&record.reference);
                }
            }
            AtomLifecycle::AppearanceChanged {
                reference,
                appearance_id,
            } => {
                self.atoms
                    .get_mut(reference)
                    .ok_or(WorldStateError::IncompleteAtomState(*reference))?
                    .appearance_id = *appearance_id;
            }
            AtomLifecycle::Moved { reference, x, y } => {
                let atom = self
                    .atoms
                    .get_mut(reference)
                    .ok_or(WorldStateError::IncompleteAtomState(*reference))?;
                atom.x = *x;
                atom.y = *y;
            }
            AtomLifecycle::DirectionChanged {
                reference,
                direction,
                appearance_id,
            } => {
                let atom = self
                    .atoms
                    .get_mut(reference)
                    .ok_or(WorldStateError::IncompleteAtomState(*reference))?;
                atom.direction = *direction;
                atom.appearance_id = *appearance_id;
            }
            AtomLifecycle::MovedAndDirectionChanged {
                reference,
                x,
                y,
                direction,
                appearance_id,
            } => {
                let atom = self
                    .atoms
                    .get_mut(reference)
                    .ok_or(WorldStateError::IncompleteAtomState(*reference))?;
                atom.x = *x;
                atom.y = *y;
                atom.direction = *direction;
                atom.appearance_id = *appearance_id;
            }
            AtomLifecycle::Unknown { .. } => {}
        }
        Ok(operation)
    }

    fn decode_atom_lifecycle(&self, payload: &[u8]) -> Result<AtomLifecycle, WorldStateError> {
        let coordinate = |zero_based: u16, axis: usize| {
            if zero_based >= self.dimensions[axis] {
                Err(WorldStateError::CoordinateOverflow)
            } else {
                zero_based
                    .checked_add(1)
                    .ok_or(WorldStateError::CoordinateOverflow)
            }
        };
        if payload.starts_with(&[1, 0]) && payload.len() >= 65 {
            let batch = decode_atom_creation_batch(payload)?;
            let ordinary = batch
                .records
                .chunks_exact(53)
                .map(decode_atom_creation_record_fields)
                .collect::<Result<Vec<_>, _>>();
            if ordinary.is_err() {
                if batch.fixed_tail != [0; 9] {
                    return Err(WorldStateError::InvalidInitialAtomRecord { index: 0 });
                }
                let mut references = Vec::with_capacity(usize::from(batch.record_count));
                for (index, record) in batch.records.chunks_exact(53).enumerate() {
                    let slot = index as u32;
                    let reference = decode_initial_atom_record_reference(record, index as u32)
                        .map_err(|_| WorldStateError::InvalidInitialAtomRecord { index })?;
                    if self.has_atom(reference) || references.contains(&reference) {
                        return Err(WorldStateError::DuplicateAtom(reference));
                    }
                    if self.has_atom_slot(slot) {
                        return Err(WorldStateError::DuplicateAtomSlot(slot));
                    }
                    references.push(reference);
                }
                return Ok(AtomLifecycle::Initialized(references));
            }
            let mut atoms = Vec::with_capacity(usize::from(batch.record_count));
            let mut batch_references = HashSet::with_capacity(usize::from(batch.record_count));
            let mut batch_slots = HashSet::with_capacity(usize::from(batch.record_count));
            for record in batch.records.chunks_exact(53) {
                let fields = decode_atom_creation_record_fields(record)?;
                if self.has_atom(fields.reference) || !batch_references.insert(fields.reference) {
                    return Err(WorldStateError::DuplicateAtom(fields.reference));
                }
                if self.has_atom_slot(fields.slot) || !batch_slots.insert(fields.slot) {
                    return Err(WorldStateError::DuplicateAtomSlot(fields.slot));
                }
                self.require_appearance(fields.appearance_id)?;
                atoms.push(AtomState {
                    slot: fields.slot,
                    reference: fields.reference,
                    x: coordinate(fields.x_minus_one, 0)?,
                    y: coordinate(fields.y_minus_one, 1)?,
                    direction: fields.direction,
                    appearance_id: fields.appearance_id,
                });
            }
            return Ok(AtomLifecycle::Created(atoms));
        }
        if payload == [1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0] {
            return Ok(AtomLifecycle::Initialized(Vec::new()));
        }
        if payload.starts_with(&[1, 1]) {
            let batch = decode_atom_removal_batch(payload)?;
            let mut removals = Vec::with_capacity(batch.record_count());
            let mut batch_references = HashSet::with_capacity(batch.record_count());
            for record in batch.records.chunks_exact(6) {
                let record = crate::wire::decode_atom_removal_record(record)?;
                if !self.has_atom(record.reference) {
                    return Err(WorldStateError::UnknownAtom(record.reference));
                }
                if !batch_references.insert(record.reference) {
                    return Err(WorldStateError::DuplicateAtom(record.reference));
                }
                let expected_slot = self
                    .atoms
                    .get(&record.reference)
                    .map(|atom| atom.slot)
                    .or_else(|| self.initialized_atoms.get(&record.reference).copied())
                    .expect("has_atom checked");
                if record.slot != expected_slot {
                    return Err(WorldStateError::AtomSlotMismatch {
                        reference: record.reference,
                        expected: expected_slot,
                        actual: record.slot,
                    });
                }
                removals.push(AtomRemoval {
                    slot: record.slot,
                    reference: record.reference,
                });
            }
            return Ok(AtomLifecycle::Removed(removals));
        }
        let (reference, operation) = match payload.len() {
            22 => {
                let f = crate::wire::decode_appearance_reassignment_fields(payload)?;
                self.require_appearance(f.appearance_id)?;
                (
                    f.reference,
                    AtomLifecycle::AppearanceChanged {
                        reference: f.reference,
                        appearance_id: f.appearance_id,
                    },
                )
            }
            34 => {
                let f = decode_object_spatial_update_fields(payload)?;
                (
                    f.reference,
                    AtomLifecycle::Moved {
                        reference: f.reference,
                        x: coordinate(f.x_minus_one, 0)?,
                        y: coordinate(f.y_minus_one, 1)?,
                    },
                )
            }
            29 => {
                let f = decode_direction_update_fields(payload)?;
                self.require_appearance(f.appearance_id)?;
                (
                    f.reference,
                    AtomLifecycle::DirectionChanged {
                        reference: f.reference,
                        direction: f.direction,
                        appearance_id: f.appearance_id,
                    },
                )
            }
            51 => {
                let f = decode_combined_object_update_fields(payload)?;
                self.require_appearance(f.appearance_id)?;
                (
                    f.reference,
                    AtomLifecycle::MovedAndDirectionChanged {
                        reference: f.reference,
                        x: coordinate(f.x_minus_one, 0)?,
                        y: coordinate(f.y_minus_one, 1)?,
                        direction: f.direction,
                        appearance_id: f.appearance_id,
                    },
                )
            }
            _ => {
                // Every retained lifecycle grammar uses family prefix 1.
                // A non-matching body with that prefix is therefore a
                // malformed/truncated known-family candidate, not a safe
                // state-neutral extension.
                if payload.is_empty() || payload.first() == Some(&1) {
                    return Err(WorldStateError::Wire(
                        DecodeError::InvalidInitializationPacket,
                    ));
                }
                let structural = decode_atom_lifecycle_payload_bounded(payload, payload.len())?;
                if matches!(structural, AtomLifecyclePayload::Unknown(_)) {
                    return Ok(AtomLifecycle::Unknown {
                        discriminator: payload.first().copied(),
                        length: payload.len(),
                    });
                }
                return Err(WorldStateError::Wire(
                    DecodeError::InvalidInitializationPacket,
                ));
            }
        };
        if !self.has_atom(reference) {
            return Err(WorldStateError::UnknownAtom(reference));
        }
        Ok(operation)
    }

    fn require_appearance(&self, id: u32) -> Result<(), WorldStateError> {
        if self.appearances.contains(&id) {
            Ok(())
        } else {
            Err(WorldStateError::UnknownAppearance(id))
        }
    }
}
