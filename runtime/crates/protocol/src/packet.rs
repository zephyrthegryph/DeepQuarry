//! Typed packet dispatch for the interactive BYOND 516.1687 protocol.
//!
//! Transport framing and RUNSUB decryption happen before this layer. Keeping
//! dispatch payload-oriented lets callers use the same API for captured,
//! synthetic, and live frames.

use crate::{
    codec::{WireDecode, WireEncode, WireError},
    initialization::{
        CLIENT_INITIALIZATION_ACK_TYPE, CLIENT_INPUT_STATE_TYPE, CLIENT_PHASE_ONE_TYPE,
        CLIENT_PHASE_TWO_ACK_TYPE, CLIENT_VIEW_READY_TYPE, IconDimensionState,
        InitializationControlState, InitializationOrderError,
        InitializationSignal as ServerInitializationSignal, TickTimingState,
    },
    input::{ClientCommand, InputState, ViewReady},
    resources::{
        CACHE_LIST_TYPE, CLIENT_RESOURCE_REGISTRATION_TYPE, LARGE_FRAME_TYPE,
        RESOURCE_EXCHANGE_TYPE, ResourceCacheAdvertisement, ResourceExchangePayload,
        ResourceRequest, decode_client_resource_registration, decode_large_server_frame,
        decode_resource_cache_advertisements, decode_resource_exchange_payload,
        decode_resource_request, encode_resource_cache_advertisements,
        encode_resource_exchange_payload,
    },
    transport::DecodeError,
    typed_value::ClientCidNamespaceState,
    ui::{
        AlertReply, AlertRequest, BrowserStateError, BrowserStateTracker,
        CLIENT_STAT_PANEL_SELECTION_TYPE, IncomingTextState, PromptReply, PromptRequest,
        SoundChannelTracker, StatPanelSelection, StatPanelState, StatPanelStateError,
        TargetedOutputState, UiCorrelationError, UiCorrelationState, WinsetState, WinsetStateError,
    },
    wire::{
        ANIMATION_UPDATE_TYPE, APPEARANCE_ASSIGNMENT_TYPE, APPEARANCE_DESCRIPTION_TYPE,
        AREA_APPEARANCE_STREAM_TYPE, ATOM_LIFECYCLE_TYPE, BROWSER_CONTENT_TYPE,
        CLIENT_IMAGE_ADD_TYPE, CLIENT_IMAGE_REMOVE_TYPE, CLIENT_INVOKE_VERB_TYPE, CLIENT_QUIT_TYPE,
        CLIENT_TOPIC_TYPE, ICON_DIMENSIONS_TYPE, INCOMING_TEXT_TYPE, INITIALIZATION_COMPLETE_TYPE,
        INTERFACE_DEFINITION_TYPE, MAP_INITIALIZATION_TYPE, REGISTER_VERB_TYPE, RESOURCE_NAME_TYPE,
        SCREEN_UPDATE_TYPE, SERVER_ALERT_TYPE, SERVER_DISCONNECT_TYPE, SERVER_INFORMATION_TYPE,
        SERVER_PHASE_THREE_TYPE, SERVER_PHASE_TWO_TYPE, SERVER_PROMPT_TYPE, SOUND_COMMAND_TYPE,
        TARGETED_OUTPUT_TYPE, TICK_INTERVAL_TYPE, TURF_APPEARANCE_STREAM_TYPE, VIEW_BOUNDS_TYPE,
        VIEWPORT_UPDATE_TYPE, WINSET_TYPE,
    },
    world::{
        AnimationStateTracker, AnimationUpdate, AreaComposition, AtomLifecyclePayload,
        ClientVisualStateError, ClientVisualStateTracker, MapUpdatePayload, TileAppearanceStream,
        ViewportUpdate, VisibilityState, VisibilityStateError, WorldStateError, WorldStreamState,
        decode_animation_update, decode_area_composition_structural,
        decode_atom_lifecycle_payload_bounded, decode_map_update_payload_bounded,
        decode_tile_appearance_stream, decode_viewport_update, encode_area_composition,
        encode_atom_lifecycle_payload, encode_client_image_remove_payload,
        encode_map_update_payload, encode_screen_updates_payload,
        encode_tile_appearance_stream_payload, encode_viewport_update_payload,
    },
};

use core::fmt;
use std::collections::HashSet;

pub use crate::wire::{
    AppearanceAssignment, AppearanceDescription, BrowserContent, ClientAcknowledgement,
    ClientImageAdd, ClientQuit, ClientTopicRequest, FixedVerbArgumentDescriptor, IconDimensions,
    IncomingText, InstantVerbTail, InterfaceDefinition, OrdinaryVerbTail, RegisteredVerb,
    RegisteredVerbDeclaration, RegisteredVerbTail, ResourceName, ScreenUpdate,
    ServerDisconnectCode, ServerInformation, ServerPhaseThree5161687, ServerPhaseTwo5161687,
    SoundCommand, TargetedOutput, TickInterval, VerbDescriptorProfile, VerbInputClass,
    VerbSourceMode, ViewLayout, ViewOverscan, WinsetCommand, decode_appearance_assignment,
    decode_appearance_description, decode_browser_content, decode_browser_content_with_limits,
    decode_client_acknowledgement, decode_client_image_add, decode_client_image_remove,
    decode_client_quit, decode_client_topic_request, decode_empty_initialization_payload,
    decode_icon_dimensions, decode_incoming_text, decode_incoming_text_with_limit,
    decode_instant_verb_tail, decode_interface_definition, decode_interface_definition_with_limit,
    decode_ordinary_verb_tail, decode_registered_verb, decode_registered_verb_declaration,
    decode_resource_name, decode_screen_updates, decode_server_disconnect,
    decode_server_information, decode_server_phase_three_516_1687,
    decode_server_phase_two_516_1687, decode_sound_command, decode_targeted_output,
    decode_targeted_output_with_limits, decode_tick_interval, decode_view_bounds,
    decode_view_layout, decode_winset_command, decode_winset_command_with_limits,
    encode_animation_update_payload, encode_appearance_assignment_payload,
    encode_appearance_description_payload, encode_browser_content_payload,
    encode_browser_content_payload_with_limits, encode_client_topic_request_payload,
    encode_icon_dimensions_payload, encode_incoming_text_payload, encode_instant_verb_tail,
    encode_interface_definition_payload, encode_interface_definition_payload_with_limit,
    encode_ordinary_verb_tail, encode_registered_verb_declaration, encode_registered_verb_payload,
    encode_resource_name_payload, encode_server_disconnect_payload,
    encode_server_information_payload, encode_server_phase_three_516_1687,
    encode_server_phase_two_516_1687, encode_sound_command_payload, encode_targeted_output_payload,
    encode_targeted_output_payload_with_limits, encode_tick_interval_payload,
    encode_view_bounds_payload, encode_view_layout_payload, encode_winset_command_payload,
    encode_winset_command_payload_with_limits,
};

/// Outer interactive packet identifiers grouped by direction.
pub mod kind {
    pub mod client {
        pub use crate::ui::CLIENT_STAT_PANEL_SELECTION_TYPE as STAT_PANEL_SELECTION;
        pub use crate::wire::{
            CLIENT_INITIALIZATION_ACK_TYPE as INITIALIZATION_ACK,
            CLIENT_INPUT_STATE_TYPE as INPUT_STATE, CLIENT_INVOKE_VERB_TYPE as INVOKE_VERB,
            CLIENT_PHASE_ONE_TYPE as PHASE_ONE, CLIENT_PHASE_TWO_ACK_TYPE as PHASE_TWO_ACK,
            CLIENT_QUIT_TYPE as QUIT, CLIENT_RESOURCE_REGISTRATION_TYPE as SELECT_RESOURCE,
            CLIENT_TOPIC_TYPE as TOPIC, CLIENT_VIEW_READY_TYPE as VIEW_READY,
            RESOURCE_EXCHANGE_TYPE as RESOURCE_REQUEST, SERVER_ALERT_TYPE as ALERT_REPLY,
            SERVER_PROMPT_TYPE as PROMPT_REPLY,
        };
    }

    pub mod server {
        pub use crate::wire::{
            ANIMATION_UPDATE_TYPE as ANIMATION, APPEARANCE_ASSIGNMENT_TYPE as ASSIGN_APPEARANCE,
            APPEARANCE_DESCRIPTION_TYPE as APPEARANCE, BROWSER_CONTENT_TYPE as BROWSER_CONTENT,
            CACHE_LIST_TYPE as CACHE_LIST, CLIENT_IMAGE_ADD_TYPE as IMAGE_ADD,
            CLIENT_IMAGE_REMOVE_TYPE as IMAGE_REMOVE, ICON_DIMENSIONS_TYPE as ICON_DIMENSIONS,
            INCOMING_TEXT_TYPE as TEXT, INITIALIZATION_COMPLETE_TYPE as INITIALIZATION_COMPLETE,
            INTERFACE_DEFINITION_TYPE as INTERFACE, MAP_INITIALIZATION_TYPE as MAP_UPDATE,
            REGISTER_VERB_TYPE as REGISTER_VERB, RESOURCE_EXCHANGE_TYPE as RESOURCE_EXCHANGE,
            RESOURCE_NAME_TYPE as RESOURCE_NAME, SCREEN_UPDATE_TYPE as SCREEN_UPDATE,
            SERVER_ALERT_TYPE as ALERT, SERVER_DISCONNECT_TYPE as DISCONNECT,
            SERVER_INFORMATION_TYPE as INFORMATION, SERVER_PHASE_THREE_TYPE as PHASE_THREE,
            SERVER_PHASE_TWO_TYPE as PHASE_TWO, SERVER_PROMPT_TYPE as PROMPT,
            SOUND_COMMAND_TYPE as SOUND, TARGETED_OUTPUT_TYPE as OUTPUT,
            TICK_INTERVAL_TYPE as TICK_INTERVAL, TURF_APPEARANCE_STREAM_TYPE as TURF_STREAM,
            VIEW_BOUNDS_TYPE as VIEW_BOUNDS, VIEWPORT_UPDATE_TYPE as VIEWPORT_UPDATE,
            WINSET_TYPE as WINSET,
        };
        pub use crate::wire::{
            AREA_APPEARANCE_STREAM_TYPE as AREA_STREAM, ATOM_LIFECYCLE_TYPE as ATOM_LIFECYCLE,
            LARGE_FRAME_TYPE as EXTENDED_TRANSPORT,
        };
        pub const WORLD_CONTROL: u16 = 0x0038;
        pub const SERVER_CONTROL: u16 = 0x0071;
        pub const INITIALIZATION_CONTROL_A: u16 = 0x008d;
        pub const INITIALIZATION_CONTROL_B: u16 = 0x00cd;
    }
}

/// A decrypted packet whose type and payload have not yet been interpreted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RawPacket<'a> {
    pub kind: u16,
    pub payload: &'a [u8],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ViewCenterAppearance {
    /// MapIcon/appearance reference installed as the client's view center.
    pub appearance_reference: u32,
    /// Optional signed pixel-bound adjustments in client storage order.
    pub pixel_bounds: Option<[i16; 4]>,
}

impl ViewCenterAppearance {
    pub fn encode_payload(self) -> Vec<u8> {
        let mut out = Vec::with_capacity(if self.pixel_bounds.is_some() { 12 } else { 4 });
        out.extend_from_slice(&self.appearance_reference.to_le_bytes());
        if let Some(bounds) = self.pixel_bounds {
            for value in bounds {
                out.extend_from_slice(&value.to_le_bytes());
            }
        }
        out
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClientMobReference {
    pub reference: u32,
}

pub const fn encode_server_control_payload(value: ClientMobReference) -> [u8; 4] {
    value.reference.to_le_bytes()
}

/// What follows the script in a non-empty `0x008d` ([`ServerPacket::ClientScript`]).
pub const CLIENT_SCRIPT_TRAILER: &[u8] = b"\0\n\0";

/// The observed `0x0018`, `0x008d`, and `0x00cd` control forms all carry an
/// empty payload. Keeping one canonical helper makes their constraint clear.
pub const fn encode_empty_control_payload() -> [u8; 0] {
    []
}

/// Server packets with unambiguous, capture-backed payload grammars.
///
/// World-stream packets have bounded structural representations here; the
/// stateful decoder additionally validates world dimensions and applies their
/// state effects.
/// Completely unknown identifiers use [`ServerPacket::Unknown`].
#[derive(Debug, Clone, PartialEq)]
pub enum ServerPacket<'a> {
    Disconnect(ServerDisconnectCode),
    RegisterVerb(RegisteredVerbDeclaration<'a>),
    InitializationComplete,
    Text(IncomingText<'a>),
    AppearanceAssignment(AppearanceAssignment),
    Appearance(AppearanceDescription<'a>),
    MapUpdate(MapUpdatePayload<'a>),
    AtomLifecycle(AtomLifecyclePayload<'a>),
    /// Canonical owned representation of an arbitrary mixed ten-section
    /// lifecycle packet. Decode it with `decode_lifecycle_mixed` because its
    /// grammar depends on negotiated per-connection context.
    LifecycleMixed(Box<crate::wire::LifecycleMixedPacket>),
    AreaComposition(AreaComposition),
    ClientImageAdd(ClientImageAdd<'a>),
    ClientImageRemove(u32),
    ScreenUpdates(Vec<ScreenUpdate<'a>>),
    PhaseTwo(ServerPhaseTwo5161687),
    PhaseThree(ServerPhaseThree5161687<'a>),
    ViewBounds(ViewLayout),
    TickInterval(TickInterval),
    Prompt(PromptRequest<'a>),
    Alert(AlertRequest<'a>),
    Sound(SoundCommand),
    Information(ServerInformation<'a>),
    BrowserContent(BrowserContent<'a>),
    TargetedOutput(TargetedOutput<'a>),
    Winset(WinsetCommand<'a>),
    Interface(InterfaceDefinition<'a>),
    IconDimensions(IconDimensions),
    ResourceName(ResourceName<'a>),
    CacheList(Vec<ResourceCacheAdvertisement>),
    ResourceExchange(ResourceExchangePayload<'a>),
    TurfStream(TileAppearanceStream<'a>),
    ViewportUpdate(ViewportUpdate<'a>),
    Animation(AnimationUpdate),
    ViewCenterAppearance(ViewCenterAppearance),
    ClientMobReference(ClientMobReference),
    InitializationControlA,
    /// `0x008d` for a world with a `client.script`: the script text, NUL, then `\n` NUL (`interface_probe.dm` and the
    /// FluffStation login; what the `\n` field holds is not settled: it is the same in both). A world without one sends
    /// the empty [`ServerPacket::InitializationControlA`].
    ClientScript(&'a [u8]),
    InitializationControlB,
    /// The `0x00a0` extended transport path must be decoded before payload dispatch.
    ExtendedTransport(RawPacket<'a>),
    Unknown(RawPacket<'a>),
}

/// Failure to construct the payload represented by a [`ServerPacket`].
///
/// A packet produced by [`ServerPacket::decode`] always re-encodes. Errors can
/// occur for caller-constructed values whose fields cannot be represented by
/// the proven 516.1687 grammar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ServerPacketEncodeError {
    InvalidPacket { kind: u16 },
    RawKnownSelectorRequiresTypedVariant { kind: u16 },
    Wire(WireError),
}

impl fmt::Display for ServerPacketEncodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidPacket { kind } => {
                write!(
                    f,
                    "packet {kind:#06x} cannot be encoded from the supplied fields"
                )
            }
            Self::RawKnownSelectorRequiresTypedVariant { kind } => write!(
                f,
                "known packet {kind:#06x} must be encoded through its typed variant"
            ),
            Self::Wire(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for ServerPacketEncodeError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::InvalidPacket { .. } | Self::RawKnownSelectorRequiresTypedVariant { .. } => None,
            Self::Wire(error) => Some(error),
        }
    }
}

impl From<WireError> for ServerPacketEncodeError {
    fn from(value: WireError) -> Self {
        Self::Wire(value)
    }
}

/// Stateful failure while preparing server packets whose validity depends on
/// earlier packets in the same client session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OutboundServerError {
    Packet(ServerPacketEncodeError),
    MalformedAppearance,
    UnregisteredResource { registration_index: u32 },
    ProtectedPacketRequiresTypedVariant { kind: u16 },
}

impl fmt::Display for OutboundServerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Packet(error) => error.fmt(f),
            Self::MalformedAppearance => {
                f.write_str("appearance does not have a validated icon-resource section")
            }
            Self::UnregisteredResource { registration_index } => write!(
                f,
                "appearance references unregistered resource index {registration_index}"
            ),
            Self::ProtectedPacketRequiresTypedVariant { kind } => write!(
                f,
                "packet {kind:#06x} must use its typed variant for stateful validation"
            ),
        }
    }
}

impl std::error::Error for OutboundServerError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Packet(error) => Some(error),
            Self::MalformedAppearance
            | Self::UnregisteredResource { .. }
            | Self::ProtectedPacketRequiresTypedVariant { .. } => None,
        }
    }
}

impl From<ServerPacketEncodeError> for OutboundServerError {
    fn from(value: ServerPacketEncodeError) -> Self {
        Self::Packet(value)
    }
}

impl<'a> ServerPacket<'a> {
    pub fn decode_lifecycle_mixed(
        payload: &[u8],
        context: crate::wire::LifecycleMixedCodecContext,
    ) -> Result<ServerPacket<'static>, WireError> {
        Ok(ServerPacket::LifecycleMixed(Box::new(
            crate::wire::decode_lifecycle_mixed_packet(payload, context)?,
        )))
    }

    /// Decode a decrypted server payload.
    pub fn decode(kind: u16, payload: &'a [u8]) -> Result<Self, DecodeError> {
        Self::decode_with_context(kind, payload, ServerDecodeContext::default())
    }

    /// Decode with explicit limits for payload families whose declarations can
    /// otherwise allocate or retain unbounded attacker-controlled data.
    pub fn decode_with_context(
        kind: u16,
        payload: &'a [u8],
        context: ServerDecodeContext,
    ) -> Result<Self, DecodeError> {
        Ok(match kind {
            SERVER_DISCONNECT_TYPE => Self::Disconnect(decode_server_disconnect(payload)?),
            REGISTER_VERB_TYPE => Self::RegisterVerb(decode_registered_verb_declaration(payload)?),
            INITIALIZATION_COMPLETE_TYPE => {
                decode_empty_initialization_payload(payload)?;
                Self::InitializationComplete
            }
            INCOMING_TEXT_TYPE => Self::Text(decode_incoming_text(payload)?),
            APPEARANCE_ASSIGNMENT_TYPE => {
                Self::AppearanceAssignment(decode_appearance_assignment(payload)?)
            }
            APPEARANCE_DESCRIPTION_TYPE => {
                Self::Appearance(decode_appearance_description(payload)?)
            }
            MAP_INITIALIZATION_TYPE => Self::MapUpdate(decode_map_update_payload_bounded(
                payload,
                context.maximum_world_payload_len,
            )?),
            CLIENT_IMAGE_ADD_TYPE => Self::ClientImageAdd(decode_client_image_add(payload)?),
            CLIENT_IMAGE_REMOVE_TYPE => {
                Self::ClientImageRemove(decode_client_image_remove(payload)?)
            }
            SCREEN_UPDATE_TYPE => Self::ScreenUpdates(decode_screen_updates(payload)?),
            SERVER_PHASE_TWO_TYPE => Self::PhaseTwo(decode_server_phase_two_516_1687(payload)?),
            SERVER_PHASE_THREE_TYPE => {
                Self::PhaseThree(decode_server_phase_three_516_1687(payload)?)
            }
            VIEW_BOUNDS_TYPE => Self::ViewBounds(decode_view_layout(payload)?),
            TICK_INTERVAL_TYPE => Self::TickInterval(decode_tick_interval(payload)?),
            SERVER_PROMPT_TYPE => Self::Prompt(
                PromptRequest::decode_exact(payload)
                    .map_err(|_| DecodeError::InvalidInitializationPacket)?,
            ),
            SERVER_ALERT_TYPE => Self::Alert(
                AlertRequest::decode_exact(payload)
                    .map_err(|_| DecodeError::InvalidInitializationPacket)?,
            ),
            SOUND_COMMAND_TYPE => Self::Sound(decode_sound_command(payload)?),
            SERVER_INFORMATION_TYPE => Self::Information(decode_server_information(payload)?),
            BROWSER_CONTENT_TYPE => Self::BrowserContent(decode_browser_content_with_limits(
                payload,
                context.maximum_browser_html_len,
                context.maximum_browser_options_len,
            )?),
            TARGETED_OUTPUT_TYPE => Self::TargetedOutput(decode_targeted_output_with_limits(
                payload,
                context.maximum_targeted_output_value_len,
                context.maximum_targeted_output_control_len,
            )?),
            WINSET_TYPE => Self::Winset(decode_winset_command_with_limits(
                payload,
                context.maximum_winset_control_len,
                context.maximum_winset_parameters_len,
            )?),
            INTERFACE_DEFINITION_TYPE => Self::Interface(decode_interface_definition_with_limit(
                payload,
                context.maximum_interface_definition_len,
            )?),
            ICON_DIMENSIONS_TYPE => Self::IconDimensions(decode_icon_dimensions(payload)?),
            RESOURCE_NAME_TYPE => Self::ResourceName(decode_resource_name(payload)?),
            CACHE_LIST_TYPE => Self::CacheList(decode_resource_cache_advertisements(payload)?),
            RESOURCE_EXCHANGE_TYPE => Self::ResourceExchange(
                decode_resource_exchange_payload(payload, context.maximum_resource_len)
                    .map_err(|_| DecodeError::InvalidInitializationPacket)?,
            ),
            TURF_APPEARANCE_STREAM_TYPE => {
                Self::TurfStream(decode_tile_appearance_stream(payload)?)
            }
            VIEWPORT_UPDATE_TYPE => Self::ViewportUpdate(decode_viewport_update(payload)?),
            ANIMATION_UPDATE_TYPE => Self::Animation(decode_animation_update(payload)?),
            kind::server::WORLD_CONTROL => {
                if payload.len() != 4 && payload.len() != 12 {
                    return Err(DecodeError::InvalidInitializationPacket);
                }
                let pixel_bounds = (payload.len() == 12).then(|| {
                    std::array::from_fn(|index| {
                        let at = 4 + index * 2;
                        i16::from_le_bytes([payload[at], payload[at + 1]])
                    })
                });
                Self::ViewCenterAppearance(ViewCenterAppearance {
                    appearance_reference: u32::from_le_bytes(payload[..4].try_into().unwrap()),
                    pixel_bounds,
                })
            }
            kind::server::SERVER_CONTROL => {
                let bytes: [u8; 4] = payload
                    .try_into()
                    .map_err(|_| DecodeError::InvalidInitializationPacket)?;
                Self::ClientMobReference(ClientMobReference {
                    reference: u32::from_le_bytes(bytes),
                })
            }
            kind::server::INITIALIZATION_CONTROL_A if payload.is_empty() => Self::InitializationControlA,
            kind::server::INITIALIZATION_CONTROL_A => {
                let script = payload
                    .strip_suffix(CLIENT_SCRIPT_TRAILER)
                    .filter(|script| !script.contains(&0))
                    .ok_or(DecodeError::InvalidInitializationPacket)?;
                Self::ClientScript(script)
            }
            kind::server::INITIALIZATION_CONTROL_B => {
                decode_empty_initialization_payload(payload)?;
                Self::InitializationControlB
            }
            ATOM_LIFECYCLE_TYPE => Self::AtomLifecycle(decode_atom_lifecycle_payload_bounded(
                payload,
                context.maximum_world_payload_len,
            )?),
            AREA_APPEARANCE_STREAM_TYPE => {
                if payload.len() > context.maximum_world_payload_len {
                    return Err(DecodeError::FrameTooLarge {
                        declared: payload.len(),
                        maximum: context.maximum_world_payload_len,
                    });
                }
                Self::AreaComposition(decode_area_composition_structural(payload)?)
            }
            LARGE_FRAME_TYPE => Self::ExtendedTransport(RawPacket { kind, payload }),
            _ => Self::Unknown(RawPacket { kind, payload }),
        })
    }

    pub const fn kind(&self) -> u16 {
        match self {
            Self::Disconnect(_) => SERVER_DISCONNECT_TYPE,
            Self::RegisterVerb(_) => REGISTER_VERB_TYPE,
            Self::InitializationComplete => INITIALIZATION_COMPLETE_TYPE,
            Self::Text(_) => INCOMING_TEXT_TYPE,
            Self::AppearanceAssignment(_) => APPEARANCE_ASSIGNMENT_TYPE,
            Self::Appearance(_) => APPEARANCE_DESCRIPTION_TYPE,
            Self::MapUpdate(_) => MAP_INITIALIZATION_TYPE,
            Self::AtomLifecycle(_) => ATOM_LIFECYCLE_TYPE,
            Self::LifecycleMixed(_) => ATOM_LIFECYCLE_TYPE,
            Self::AreaComposition(_) => AREA_APPEARANCE_STREAM_TYPE,
            Self::ClientImageAdd(_) => CLIENT_IMAGE_ADD_TYPE,
            Self::ClientImageRemove(_) => CLIENT_IMAGE_REMOVE_TYPE,
            Self::ScreenUpdates(_) => SCREEN_UPDATE_TYPE,
            Self::PhaseTwo(_) => SERVER_PHASE_TWO_TYPE,
            Self::PhaseThree(_) => SERVER_PHASE_THREE_TYPE,
            Self::ViewBounds(_) => VIEW_BOUNDS_TYPE,
            Self::TickInterval(_) => TICK_INTERVAL_TYPE,
            Self::Prompt(_) => SERVER_PROMPT_TYPE,
            Self::Alert(_) => SERVER_ALERT_TYPE,
            Self::Sound(_) => SOUND_COMMAND_TYPE,
            Self::Information(_) => SERVER_INFORMATION_TYPE,
            Self::BrowserContent(_) => BROWSER_CONTENT_TYPE,
            Self::TargetedOutput(_) => TARGETED_OUTPUT_TYPE,
            Self::Winset(_) => WINSET_TYPE,
            Self::Interface(_) => INTERFACE_DEFINITION_TYPE,
            Self::IconDimensions(_) => ICON_DIMENSIONS_TYPE,
            Self::ResourceName(_) => RESOURCE_NAME_TYPE,
            Self::CacheList(_) => CACHE_LIST_TYPE,
            Self::ResourceExchange(_) => RESOURCE_EXCHANGE_TYPE,
            Self::TurfStream(_) => TURF_APPEARANCE_STREAM_TYPE,
            Self::ViewportUpdate(_) => VIEWPORT_UPDATE_TYPE,
            Self::Animation(_) => ANIMATION_UPDATE_TYPE,
            Self::ViewCenterAppearance(_) => kind::server::WORLD_CONTROL,
            Self::ClientMobReference(_) => kind::server::SERVER_CONTROL,
            Self::InitializationControlA | Self::ClientScript(_) => kind::server::INITIALIZATION_CONTROL_A,
            Self::InitializationControlB => kind::server::INITIALIZATION_CONTROL_B,
            Self::ExtendedTransport(raw) | Self::Unknown(raw) => raw.kind,
        }
    }

    /// Encode this packet's decrypted 516.1687 payload.
    ///
    /// Fields which remain opaque retain their original bytes losslessly.
    pub fn encode_payload(&self) -> Result<Vec<u8>, ServerPacketEncodeError> {
        let invalid = || ServerPacketEncodeError::InvalidPacket { kind: self.kind() };
        if let Self::Unknown(raw) = self
            && crate::inventory::selector(crate::inventory::Direction::ServerToClient, raw.kind)
                .is_some()
        {
            return Err(
                ServerPacketEncodeError::RawKnownSelectorRequiresTypedVariant { kind: raw.kind },
            );
        }
        Ok(match self {
            Self::Disconnect(value) => encode_server_disconnect_payload(*value).to_vec(),
            Self::RegisterVerb(value) => {
                encode_registered_verb_declaration(*value).map_err(|_| invalid())?
            }
            Self::InitializationComplete => Vec::new(),
            Self::Text(value) => encode_incoming_text_payload(*value).map_err(|_| invalid())?,
            Self::AppearanceAssignment(value) => encode_appearance_assignment_payload(*value),
            Self::Appearance(value) => {
                encode_appearance_description_payload(*value).map_err(|_| invalid())?
            }
            Self::MapUpdate(value) => {
                encode_map_update_payload(value.clone()).map_err(|_| invalid())?
            }
            Self::AtomLifecycle(value) => {
                encode_atom_lifecycle_payload(*value).map_err(|_| invalid())?
            }
            Self::LifecycleMixed(value) => crate::wire::encode_lifecycle_mixed_packet(
                value,
                crate::wire::LifecycleMixedCodecContext::PINNED_516_1687,
            )?,
            Self::AreaComposition(value) => {
                encode_area_composition(value).map_err(|_| invalid())?
            }
            Self::ClientImageAdd(value) => {
                crate::world::encode_validated_client_image_add_payload(*value)?
            }
            Self::ClientImageRemove(value) => encode_client_image_remove_payload(*value).to_vec(),
            Self::ScreenUpdates(value) => encode_screen_updates_payload(value)?,
            Self::PhaseTwo(value) => encode_server_phase_two_516_1687(*value).to_vec(),
            Self::PhaseThree(value) => {
                encode_server_phase_three_516_1687(*value).map_err(|_| {
                    ServerPacketEncodeError::InvalidPacket {
                        kind: SERVER_PHASE_THREE_TYPE,
                    }
                })?
            }
            Self::ViewBounds(value) => encode_view_layout_payload(*value),
            Self::TickInterval(value) => encode_tick_interval_payload(*value),
            Self::Prompt(value) => value.encode_to_vec()?,
            Self::Alert(value) => value.encode_to_vec()?,
            Self::Sound(value) => encode_sound_command_payload(*value),
            Self::Information(value) => {
                encode_server_information_payload(value.world_name, value.opaque_tail)
                    .map_err(|_| invalid())?
            }
            Self::BrowserContent(value) => encode_browser_content_payload_with_limits(
                value.html,
                value.options,
                value.operation,
                crate::wire::DEFAULT_MAX_BROWSER_HTML_LEN,
                crate::wire::DEFAULT_MAX_BROWSER_OPTIONS_LEN,
            )
            .map_err(|_| invalid())?,
            Self::TargetedOutput(value) => encode_targeted_output_payload_with_limits(
                value.text,
                value.control,
                crate::wire::DEFAULT_MAX_TARGETED_OUTPUT_VALUE_LEN,
                crate::wire::DEFAULT_MAX_TARGETED_OUTPUT_CONTROL_LEN,
            )
            .map_err(|_| invalid())?,
            Self::Winset(value) => encode_winset_command_payload_with_limits(
                value.control,
                value.parameters,
                crate::wire::DEFAULT_MAX_WINSET_CONTROL_LEN,
                crate::wire::DEFAULT_MAX_WINSET_PARAMETERS_LEN,
            )
            .map_err(|_| invalid())?,
            Self::Interface(value) => {
                let maximum = crate::wire::DEFAULT_MAX_INTERFACE_DEFINITION_LEN;
                if value.definition.len() > maximum {
                    return Err(crate::codec::WireError::LengthLimit { length: value.definition.len(), maximum }.into());
                }
                crate::wire::encode_world_interface_payload(value.definition, value.hub)
            }
            Self::IconDimensions(value) => encode_icon_dimensions_payload(*value).to_vec(),
            Self::ResourceName(value) => {
                encode_resource_name_payload(value.registration_index, value.filename)
                    .map_err(|_| invalid())?
            }
            Self::CacheList(value) => encode_resource_cache_advertisements(value),
            Self::ResourceExchange(value) => encode_resource_exchange_payload(*value)?,
            Self::TurfStream(value) => encode_tile_appearance_stream_payload(*value),
            Self::ViewportUpdate(value) => encode_viewport_update_payload(value)?,
            Self::Animation(value) => {
                encode_animation_update_payload(*value).map_err(|_| invalid())?
            }
            Self::ViewCenterAppearance(value) => value.encode_payload(),
            Self::ClientMobReference(value) => encode_server_control_payload(*value).to_vec(),
            Self::InitializationControlA | Self::InitializationControlB => Vec::new(),
            Self::ClientScript(script) => {
                if script.contains(&0) {
                    return Err(invalid());
                }
                [script, CLIENT_SCRIPT_TRAILER].concat()
            }
            Self::ExtendedTransport(raw) | Self::Unknown(raw) => raw.payload.to_vec(),
        })
    }
}

/// A packet decoded with the per-connection world stream state it requires.
#[derive(Debug, Clone, PartialEq)]
pub enum StatefulServerPacket<'a> {
    Packet(ServerPacket<'a>),
}

impl StatefulServerPacket<'_> {
    pub const fn kind(&self) -> u16 {
        match self {
            Self::Packet(packet) => packet.kind(),
        }
    }
}

/// Canonical ordered dispatcher for server traffic whose grammar or validity
/// depends on earlier appearance and world-dimension state.
#[derive(Debug, Clone)]
pub struct StatefulServerDecoder {
    world: WorldStreamState,
    context: ServerDecodeContext,
    animations: AnimationStateTracker,
}

impl StatefulServerDecoder {
    pub fn new(world: WorldStreamState, context: ServerDecodeContext) -> Self {
        Self {
            world,
            context,
            animations: AnimationStateTracker::default(),
        }
    }

    pub fn world(&self) -> &WorldStreamState {
        &self.world
    }

    pub fn world_mut(&mut self) -> &mut WorldStreamState {
        &mut self.world
    }

    pub fn animations(&self) -> &AnimationStateTracker {
        &self.animations
    }

    pub fn decode<'a>(
        &mut self,
        kind: u16,
        payload: &'a [u8],
    ) -> Result<StatefulServerPacket<'a>, WorldStateError> {
        match kind {
            MAP_INITIALIZATION_TYPE => {
                let packet = ServerPacket::decode_with_context(kind, payload, self.context)
                    .map_err(WorldStateError::from)?;
                let ServerPacket::MapUpdate(update) = &packet else {
                    unreachable!("map kind decoded as a different packet")
                };
                self.world.apply_map_update(update)?;
                Ok(StatefulServerPacket::Packet(packet))
            }
            ATOM_LIFECYCLE_TYPE => {
                let packet = ServerPacket::decode_with_context(kind, payload, self.context)
                    .map_err(WorldStateError::from)?;
                self.world.apply_atom_lifecycle(payload)?;
                Ok(StatefulServerPacket::Packet(packet))
            }
            AREA_APPEARANCE_STREAM_TYPE => {
                if payload.len() > self.context.maximum_world_payload_len {
                    return Err(DecodeError::FrameTooLarge {
                        declared: payload.len(),
                        maximum: self.context.maximum_world_payload_len,
                    }
                    .into());
                }
                // The operation/mapping boundary can be structurally ambiguous: an
                // instance identifier's low two bytes may also describe a mapping
                // count that happens to consume the remaining payload. Stateful
                // decoding has the authoritative tile count, so use it to locate the
                // boundary instead of accepting the first structural candidate.
                let area = self.world.decode_area(payload)?;
                self.world.apply_area(&area)?;
                let packet = ServerPacket::AreaComposition(area);
                Ok(StatefulServerPacket::Packet(packet))
            }
            TURF_APPEARANCE_STREAM_TYPE => {
                let packet = ServerPacket::decode_with_context(kind, payload, self.context)
                    .map_err(WorldStateError::from)?;
                self.world.apply_turf_stream(payload)?;
                Ok(StatefulServerPacket::Packet(packet))
            }
            ANIMATION_UPDATE_TYPE => {
                let packet = ServerPacket::decode_with_context(kind, payload, self.context)
                    .map_err(WorldStateError::from)?;
                let ServerPacket::Animation(update) = &packet else {
                    unreachable!("animation kind decoded as a different packet")
                };
                self.animations
                    .apply(update)
                    .map_err(|_| WorldStateError::Wire(DecodeError::InvalidInitializationPacket))?;
                Ok(StatefulServerPacket::Packet(packet))
            }
            APPEARANCE_ASSIGNMENT_TYPE => {
                let packet = ServerPacket::decode_with_context(kind, payload, self.context)
                    .map_err(WorldStateError::from)?;
                let ServerPacket::AppearanceAssignment(value) = &packet else {
                    unreachable!("assignment kind decoded as a different packet")
                };
                let _ = self.world.apply_appearance_assignment(*value)?;
                Ok(StatefulServerPacket::Packet(packet))
            }
            APPEARANCE_DESCRIPTION_TYPE => {
                self.world.register_appearance(payload)?;
                ServerPacket::decode_with_context(kind, payload, self.context)
                    .map(StatefulServerPacket::Packet)
                    .map_err(WorldStateError::from)
            }
            _ => ServerPacket::decode_with_context(kind, payload, self.context)
                .map(StatefulServerPacket::Packet)
                .map_err(WorldStateError::from),
        }
    }
}

/// Limits used by context-sensitive server payload decoders.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ServerDecodeContext {
    pub maximum_resource_len: usize,
    pub maximum_world_payload_len: usize,
    pub maximum_interface_definition_len: usize,
    pub maximum_browser_html_len: usize,
    pub maximum_browser_options_len: usize,
    pub maximum_targeted_output_value_len: usize,
    pub maximum_targeted_output_control_len: usize,
    pub maximum_winset_control_len: usize,
    pub maximum_winset_parameters_len: usize,
}

impl Default for ServerDecodeContext {
    fn default() -> Self {
        Self {
            maximum_resource_len: crate::resources::DEFAULT_MAX_RESOURCE_TRANSFER_LEN,
            maximum_world_payload_len: 16 * 1024 * 1024,
            maximum_interface_definition_len: crate::wire::DEFAULT_MAX_INTERFACE_DEFINITION_LEN,
            maximum_browser_html_len: crate::wire::DEFAULT_MAX_BROWSER_HTML_LEN,
            maximum_browser_options_len: crate::wire::DEFAULT_MAX_BROWSER_OPTIONS_LEN,
            maximum_targeted_output_value_len: crate::wire::DEFAULT_MAX_TARGETED_OUTPUT_VALUE_LEN,
            maximum_targeted_output_control_len:
                crate::wire::DEFAULT_MAX_TARGETED_OUTPUT_CONTROL_LEN,
            maximum_winset_control_len: crate::wire::DEFAULT_MAX_WINSET_CONTROL_LEN,
            maximum_winset_parameters_len: crate::wire::DEFAULT_MAX_WINSET_PARAMETERS_LEN,
        }
    }
}

/// An owned inner packet extracted from BYOND's extended-length `0x00a0`
/// transport wrapper. Call [`Self::decode`] to perform typed payload dispatch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LargeServerPacket {
    pub kind: u16,
    pub payload: Vec<u8>,
}

impl LargeServerPacket {
    pub fn decode(&self, context: ServerDecodeContext) -> Result<ServerPacket<'_>, DecodeError> {
        ServerPacket::decode_with_context(self.kind, &self.payload, context)
    }
}

/// Decode one complete extended-length server wrapper while preserving any
/// following transport bytes. The maximum applies to the encoded body before
/// allocation and RUNSUB verification.
pub fn decode_large_server_packet(
    input: &[u8],
    key: u32,
    maximum: usize,
) -> Result<(LargeServerPacket, &[u8]), DecodeError> {
    let (kind, payload, tail) = decode_large_server_frame(input, key, maximum)?;
    Ok((LargeServerPacket { kind, payload }, tail))
}

/// Client packets understood by the production dispatcher.
///
/// Unknown packet kinds are retained losslessly so applications can choose a
/// strict rejection policy or collect forward-compatible diagnostics.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClientPacket<'a> {
    Quit(ClientQuit),
    Command(ClientCommand<'a>),
    Topic(ClientTopicRequest<'a>),
    PhaseOne(&'a [u8]),
    PhaseTwoAck(ClientAcknowledgement<'a>),
    ViewReady(ViewReady),
    InputState(InputState),
    InitializationAck(ClientAcknowledgement<'a>),
    SelectResource(u32),
    ResourceRequest(ResourceRequest),
    PromptReply(PromptReply<'a>),
    AlertReply(AlertReply<'a>),
    StatPanelSelection(StatPanelSelection<'a>),
    Unknown(RawPacket<'a>),
}

impl<'a> ClientPacket<'a> {
    /// Decode a decrypted payload according to its outer packet type.
    ///
    /// Known types are validated strictly. Only unknown type numbers become
    /// [`ClientPacket::Unknown`]; malformed known packets return an error.
    pub fn decode(kind: u16, payload: &'a [u8]) -> Result<Self, DecodeError> {
        match kind {
            CLIENT_QUIT_TYPE => Ok(Self::Quit(decode_client_quit(payload)?)),
            CLIENT_INVOKE_VERB_TYPE => ClientCommand::decode_exact(payload)
                .map(Self::Command)
                .map_err(|_| DecodeError::InvalidInitializationPacket),
            CLIENT_TOPIC_TYPE => Ok(Self::Topic(decode_client_topic_request(payload)?)),
            CLIENT_PHASE_ONE_TYPE => Ok(Self::PhaseOne(payload)),
            CLIENT_PHASE_TWO_ACK_TYPE => {
                Ok(Self::PhaseTwoAck(decode_client_acknowledgement(payload)?))
            }
            CLIENT_VIEW_READY_TYPE => ViewReady::decode_exact(payload)
                .map(Self::ViewReady)
                .map_err(|_| DecodeError::InvalidInitializationPacket),
            CLIENT_INPUT_STATE_TYPE => InputState::decode_exact(payload)
                .map(Self::InputState)
                .map_err(|_| DecodeError::InvalidInitializationPacket),
            CLIENT_INITIALIZATION_ACK_TYPE => Ok(Self::InitializationAck(
                decode_client_acknowledgement(payload)?,
            )),
            CLIENT_RESOURCE_REGISTRATION_TYPE => Ok(Self::SelectResource(
                decode_client_resource_registration(payload)?,
            )),
            RESOURCE_EXCHANGE_TYPE => Ok(Self::ResourceRequest(decode_resource_request(payload)?)),
            SERVER_PROMPT_TYPE => PromptReply::decode_exact(payload)
                .map(Self::PromptReply)
                .map_err(|_| DecodeError::InvalidInitializationPacket),
            SERVER_ALERT_TYPE => AlertReply::decode_exact(payload)
                .map(Self::AlertReply)
                .map_err(|_| DecodeError::InvalidInitializationPacket),
            CLIENT_STAT_PANEL_SELECTION_TYPE => StatPanelSelection::decode_exact(payload)
                .map(Self::StatPanelSelection)
                .map_err(|_| DecodeError::InvalidInitializationPacket),
            _ => Ok(Self::Unknown(RawPacket { kind, payload })),
        }
    }

    pub const fn kind(&self) -> u16 {
        match self {
            Self::Quit(_) => CLIENT_QUIT_TYPE,
            Self::Command(_) => CLIENT_INVOKE_VERB_TYPE,
            Self::Topic(_) => CLIENT_TOPIC_TYPE,
            Self::PhaseOne(_) => CLIENT_PHASE_ONE_TYPE,
            Self::PhaseTwoAck(_) => CLIENT_PHASE_TWO_ACK_TYPE,
            Self::ViewReady(_) => CLIENT_VIEW_READY_TYPE,
            Self::InputState(_) => CLIENT_INPUT_STATE_TYPE,
            Self::InitializationAck(_) => CLIENT_INITIALIZATION_ACK_TYPE,
            Self::SelectResource(_) => CLIENT_RESOURCE_REGISTRATION_TYPE,
            Self::ResourceRequest(_) => RESOURCE_EXCHANGE_TYPE,
            Self::PromptReply(_) => SERVER_PROMPT_TYPE,
            Self::AlertReply(_) => SERVER_ALERT_TYPE,
            Self::StatPanelSelection(_) => CLIENT_STAT_PANEL_SELECTION_TYPE,
            Self::Unknown(raw) => raw.kind,
        }
    }
}

/// An owned plaintext packet ready for transport framing/encryption.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutboundPacket {
    pub kind: u16,
    pub payload: Vec<u8>,
}

impl OutboundPacket {
    pub const fn new(kind: u16, payload: Vec<u8>) -> Self {
        Self { kind, payload }
    }

    pub fn empty(kind: u16) -> Self {
        Self::new(kind, Vec::new())
    }

    pub fn borrowed(&self) -> RawPacket<'_> {
        RawPacket {
            kind: self.kind,
            payload: &self.payload,
        }
    }
}

/// Per-client outbound encoder enforcing packet-order invariants.
///
/// A `0x000e` cache advertisement introduces registration indices by position: its entries are registrations
/// `advertised..advertised + n` in the order sent (DreamDaemon's FluffStation login: 4102 entries, then the first
/// `browse_rsc()` advertisement is registration 4102 and its `0x00fe` names index 4102). Resource-name packets introduce
/// the index they name. An icon-bearing appearance is accepted only after its referenced index has been introduced to
/// this same builder; DreamDaemon names no icon, so an advertised index is enough. Use one builder per client session.
#[derive(Debug, Clone, Default)]
pub struct OutboundServerBuilder {
    registered_resources: HashSet<u32>,
    /// How many registrations the `0x000e` advertisements sent so far introduced.
    advertised_resources: u32,
}

impl OutboundServerBuilder {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_resource_registered(&self, registration_index: u32) -> bool {
        registration_index < self.advertised_resources
            || self.registered_resources.contains(&registration_index)
    }

    /// Encode an owned mixed lifecycle packet with the negotiated connection
    /// context. This is the context-aware counterpart to `encode`; the
    /// ordinary `ServerPacket` variant uses the pinned 516.1687 context.
    pub fn encode_lifecycle_mixed(
        &mut self,
        packet: &crate::wire::LifecycleMixedPacket,
        context: crate::wire::LifecycleMixedCodecContext,
    ) -> Result<OutboundPacket, OutboundServerError> {
        Ok(OutboundPacket::new(
            ATOM_LIFECYCLE_TYPE,
            crate::wire::encode_lifecycle_mixed_packet(packet, context)
                .map_err(ServerPacketEncodeError::Wire)?,
        ))
    }

    /// Validate stateful dependencies and construct an owned plaintext packet.
    /// State is committed only after the payload has encoded successfully.
    pub fn encode(
        &mut self,
        packet: &ServerPacket<'_>,
    ) -> Result<OutboundPacket, OutboundServerError> {
        let bypasses_typed_selector = match packet {
            ServerPacket::Unknown(raw) => {
                crate::inventory::selector(crate::inventory::Direction::ServerToClient, raw.kind)
                    .is_some()
            }
            ServerPacket::ExtendedTransport(raw) => raw.kind != LARGE_FRAME_TYPE,
            _ => false,
        };
        if bypasses_typed_selector {
            return Err(OutboundServerError::ProtectedPacketRequiresTypedVariant {
                kind: packet.kind(),
            });
        }

        let payload = packet.encode_payload()?;
        match packet {
            ServerPacket::Appearance(_) => {
                let sections = crate::world::decode_appearance_icon_sections(&payload)
                    .map_err(|_| OutboundServerError::MalformedAppearance)?;
                if let Some(registration_index) = sections.icon_resource_index()
                    && !self.is_resource_registered(registration_index)
                {
                    return Err(OutboundServerError::UnregisteredResource { registration_index });
                }
            }
            ServerPacket::ResourceName(resource) => {
                self.registered_resources
                    .insert(resource.registration_index);
            }
            ServerPacket::CacheList(entries) => {
                self.advertised_resources = u32::try_from(entries.len())
                    .ok()
                    .and_then(|n| self.advertised_resources.checked_add(n))
                    .ok_or(OutboundServerError::Packet(ServerPacketEncodeError::InvalidPacket {
                        kind: CACHE_LIST_TYPE,
                    }))?;
            }
            _ => {}
        }
        Ok(OutboundPacket::new(packet.kind(), payload))
    }
}

/// All mutable protocol state owned by one client connection.
///
/// Keeping these trackers in one non-cloneable value prevents a server from
/// accidentally sharing resource registrations, UI correlations, or world
/// references between clients.
#[derive(Debug)]
pub struct ConnectionProtocolState {
    outbound: OutboundServerBuilder,
    inbound_world: StatefulServerDecoder,
    ui: UiCorrelationState,
    visuals: ClientVisualStateTracker,
    browser: BrowserStateTracker,
    winset: WinsetState,
    stat: StatPanelState,
    targeted_output: TargetedOutputState,
    incoming_text: IncomingTextState,
    sound: SoundChannelTracker,
    timing: TickTimingState,
    icon_dimensions: Option<IconDimensionState>,
    visibility: VisibilityState,
    initialization: InitializationControlState,
    view_center: Option<ViewCenterAppearance>,
    client_mob_reference: Option<ClientMobReference>,
    client_cids: ClientCidNamespaceState,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConnectionProtocolError {
    Decode(DecodeError),
    World(WorldStateError),
    Outbound(OutboundServerError),
    Ui(UiCorrelationError),
    Browser(BrowserStateError),
    Winset(WinsetStateError),
    Stat(StatPanelStateError),
    Visual(ClientVisualStateError),
    Visibility(VisibilityStateError),
    Initialization(InitializationOrderError),
}

impl fmt::Display for ConnectionProtocolError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "connection protocol state rejected packet: {self:?}")
    }
}

impl std::error::Error for ConnectionProtocolError {}

impl ConnectionProtocolState {
    pub fn new(world: WorldStreamState, context: ServerDecodeContext) -> Self {
        let tile_count = world.tile_count();
        let z_levels = world.dimensions()[2];
        Self {
            outbound: OutboundServerBuilder::new(),
            inbound_world: StatefulServerDecoder::new(world, context),
            ui: UiCorrelationState::default(),
            visuals: ClientVisualStateTracker::new(tile_count),
            browser: BrowserStateTracker::default(),
            winset: WinsetState::default(),
            stat: StatPanelState::default(),
            targeted_output: TargetedOutputState::default(),
            incoming_text: IncomingTextState::default(),
            sound: SoundChannelTracker::default(),
            timing: TickTimingState::default(),
            icon_dimensions: None,
            visibility: VisibilityState::new(z_levels),
            initialization: InitializationControlState::default(),
            view_center: None,
            client_mob_reference: None,
            client_cids: ClientCidNamespaceState::default(),
        }
    }

    /// Decode one server-to-client packet and apply every proven state effect
    /// to this connection's canonical trackers.
    pub fn decode_and_apply_server<'a>(
        &mut self,
        kind: u16,
        payload: &'a [u8],
    ) -> Result<StatefulServerPacket<'a>, ConnectionProtocolError> {
        let decoded = self
            .inbound_world
            .decode(kind, payload)
            .map_err(ConnectionProtocolError::World)?;
        let StatefulServerPacket::Packet(packet) = &decoded;
        self.apply_decoded_server(packet)?;
        Ok(decoded)
    }

    /// Validate/encode a server packet, then apply its state effect through
    /// the same decoder path used for received traffic.
    pub fn encode_and_apply_server(
        &mut self,
        packet: &ServerPacket<'_>,
    ) -> Result<OutboundPacket, ConnectionProtocolError> {
        let encoded = self
            .outbound
            .encode(packet)
            .map_err(ConnectionProtocolError::Outbound)?;
        self.decode_and_apply_server(encoded.kind, &encoded.payload)?;
        Ok(encoded)
    }

    /// Decode one client-to-server packet and apply correlation semantics.
    pub fn decode_and_apply_client<'a>(
        &mut self,
        kind: u16,
        payload: &'a [u8],
    ) -> Result<ClientPacket<'a>, ConnectionProtocolError> {
        let packet =
            ClientPacket::decode(kind, payload).map_err(ConnectionProtocolError::Decode)?;
        match &packet {
            ClientPacket::PromptReply(reply) => self
                .ui
                .accept_prompt(*reply)
                .map_err(ConnectionProtocolError::Ui)?,
            ClientPacket::AlertReply(reply) => self
                .ui
                .accept_alert(*reply)
                .map_err(ConnectionProtocolError::Ui)?,
            ClientPacket::StatPanelSelection(selection) => {
                self.stat
                    .accept_selection(*selection)
                    .map_err(ConnectionProtocolError::Stat)?
            }
            ClientPacket::Quit(_)
            | ClientPacket::Command(_)
            | ClientPacket::Topic(_)
            | ClientPacket::PhaseOne(_)
            | ClientPacket::PhaseTwoAck(_)
            | ClientPacket::ViewReady(_)
            | ClientPacket::InputState(_)
            | ClientPacket::InitializationAck(_)
            | ClientPacket::SelectResource(_)
            | ClientPacket::ResourceRequest(_)
            | ClientPacket::Unknown(_) => {}
        }
        Ok(packet)
    }

    fn apply_decoded_server(
        &mut self,
        packet: &ServerPacket<'_>,
    ) -> Result<(), ConnectionProtocolError> {
        match packet {
            ServerPacket::Text(value) => self.incoming_text.apply(*value),
            ServerPacket::ClientImageAdd(value) => self
                .visuals
                .add_image(*value)
                .map_err(ConnectionProtocolError::Visual)?,
            ServerPacket::ClientImageRemove(handle) => self
                .visuals
                .remove_image(*handle)
                .map_err(ConnectionProtocolError::Visual)?,
            ServerPacket::Appearance(description) => {
                self.visuals.register_appearance(description.appearance_id);
            }
            ServerPacket::AtomLifecycle(_) | ServerPacket::LifecycleMixed(_) => {
                // World decoding has already applied this packet transactionally.
                // Mirror its complete live set so initialization, removal, and
                // reference reuse cannot drift from visual ownership validation.
                let references = self
                    .inbound_world
                    .world()
                    .atom_references()
                    .collect::<Vec<_>>();
                self.visuals.replace_atom_references(references);
                self.client_cids
                    .replace_table_b(self.inbound_world.world().client_cid_table_b_slots());
            }
            ServerPacket::AppearanceAssignment(value) => {
                let index = match value.target {
                    crate::wire::AppearanceAssignmentTarget::ClientMob => 0,
                    crate::wire::AppearanceAssignmentTarget::AtomTableIndex(index) => index,
                };
                self.client_cids.assign_table_a(index);
            }
            ServerPacket::ScreenUpdates(updates) => self
                .visuals
                .apply_screen_updates(updates)
                .map_err(ConnectionProtocolError::Visual)?,
            ServerPacket::ViewBounds(layout) => self
                .visibility
                .apply_layout(*layout)
                .map_err(ConnectionProtocolError::Visibility)?,
            ServerPacket::TickInterval(interval) => self.timing.apply(*interval),
            ServerPacket::Prompt(request) => self
                .ui
                .register_prompt_request(request)
                .map_err(ConnectionProtocolError::Ui)?,
            ServerPacket::Alert(request) => self
                .ui
                .register_alert(request)
                .map_err(ConnectionProtocolError::Ui)?,
            ServerPacket::Sound(command) => {
                self.sound.apply(*command);
            }
            ServerPacket::BrowserContent(content) => self
                .browser
                .apply(content)
                .map_err(ConnectionProtocolError::Browser)?,
            ServerPacket::TargetedOutput(output) => {
                self.targeted_output.apply(output);
            }
            ServerPacket::Winset(command) => self
                .winset
                .apply(command)
                .map_err(ConnectionProtocolError::Winset)?,
            ServerPacket::IconDimensions(dimensions) => {
                self.set_icon_dimensions(*dimensions);
            }
            ServerPacket::ViewportUpdate(update) => {
                match update {
                    ViewportUpdate::StatPanel(stat) => self
                        .stat
                        .apply(stat)
                        .map_err(ConnectionProtocolError::Stat)?,
                    ViewportUpdate::StatPanelDelta(delta) => self
                        .stat
                        .apply_delta(delta)
                        .map_err(ConnectionProtocolError::Stat)?,
                    ViewportUpdate::StatPanelRefresh(refresh) => {
                        self.stat
                            .apply_refresh(refresh)
                            .map_err(ConnectionProtocolError::Stat)?
                    }
                    _ => {}
                }
                self.visibility
                    .apply_update(update)
                    .map_err(ConnectionProtocolError::Visibility)?;
            }
            ServerPacket::PhaseTwo(_) => self
                .initialization
                .apply(ServerInitializationSignal::PhaseTwo)
                .map_err(ConnectionProtocolError::Initialization)?,
            ServerPacket::PhaseThree(_) => self
                .initialization
                .apply(ServerInitializationSignal::PhaseThree)
                .map_err(ConnectionProtocolError::Initialization)?,
            ServerPacket::InitializationControlB => self
                .initialization
                .apply(ServerInitializationSignal::CacheFinalized)
                .map_err(ConnectionProtocolError::Initialization)?,
            ServerPacket::InitializationControlA | ServerPacket::ClientScript(_) => self
                .initialization
                .apply(ServerInitializationSignal::BootstrapControl)
                .map_err(ConnectionProtocolError::Initialization)?,
            ServerPacket::InitializationComplete => self
                .initialization
                .apply(ServerInitializationSignal::Complete)
                .map_err(ConnectionProtocolError::Initialization)?,
            ServerPacket::ViewCenterAppearance(value) => self.view_center = Some(*value),
            ServerPacket::ClientMobReference(value) => self.client_mob_reference = Some(*value),
            ServerPacket::Disconnect(_)
            | ServerPacket::RegisterVerb(_)
            | ServerPacket::MapUpdate(_)
            | ServerPacket::AreaComposition(_)
            | ServerPacket::Information(_)
            | ServerPacket::Interface(_)
            | ServerPacket::ResourceName(_)
            | ServerPacket::CacheList(_)
            | ServerPacket::ResourceExchange(_)
            | ServerPacket::TurfStream(_)
            | ServerPacket::Animation(_)
            | ServerPacket::ExtendedTransport(_)
            | ServerPacket::Unknown(_) => {}
        }
        Ok(())
    }

    pub fn outbound(&mut self) -> &mut OutboundServerBuilder {
        &mut self.outbound
    }

    pub fn client_cids(&self) -> &ClientCidNamespaceState {
        &self.client_cids
    }

    #[must_use]
    pub fn resolve_action_client_cid(
        &self,
        action: &crate::session::SessionAction,
        argument_index: usize,
    ) -> Option<crate::typed_value::ClientCidTarget> {
        action.resolve_client_cid(argument_index, &self.client_cids)
    }

    /// Resolve the fixed mouse-header target/source against the proven
    /// automatically synchronized kind-1 connection table.
    #[must_use]
    pub fn resolve_mouse_primary_target(
        &self,
        action: &crate::session::SessionAction,
    ) -> Option<crate::typed_value::ClientCidTarget> {
        action.resolve_mouse_primary_target(&self.client_cids)
    }

    pub fn world_decoder(&mut self) -> &mut StatefulServerDecoder {
        &mut self.inbound_world
    }

    pub fn ui(&mut self) -> &mut UiCorrelationState {
        &mut self.ui
    }

    pub fn visuals(&mut self) -> &mut ClientVisualStateTracker {
        &mut self.visuals
    }

    pub fn animations(&self) -> &AnimationStateTracker {
        self.inbound_world.animations()
    }

    pub const fn initialization(&self) -> InitializationControlState {
        self.initialization
    }

    pub const fn view_center(&self) -> Option<ViewCenterAppearance> {
        self.view_center
    }

    pub const fn client_mob_reference(&self) -> Option<ClientMobReference> {
        self.client_mob_reference
    }

    pub fn browser(&mut self) -> &mut BrowserStateTracker {
        &mut self.browser
    }

    pub fn winset(&mut self) -> &mut WinsetState {
        &mut self.winset
    }

    pub fn stat(&mut self) -> &mut StatPanelState {
        &mut self.stat
    }

    pub fn targeted_output(&mut self) -> &mut TargetedOutputState {
        &mut self.targeted_output
    }

    pub fn incoming_text(&mut self) -> &mut IncomingTextState {
        &mut self.incoming_text
    }

    pub fn sound(&mut self) -> &mut SoundChannelTracker {
        &mut self.sound
    }

    pub fn timing(&mut self) -> &mut TickTimingState {
        &mut self.timing
    }

    pub const fn icon_dimensions(&self) -> Option<IconDimensionState> {
        self.icon_dimensions
    }

    pub fn set_icon_dimensions(&mut self, dimensions: IconDimensions) -> IconDimensionState {
        let state = IconDimensionState::from_wire(dimensions);
        self.icon_dimensions = Some(state);
        state
    }

    pub fn visibility(&mut self) -> &mut VisibilityState {
        &mut self.visibility
    }
}
