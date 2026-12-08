//! Login and world-initialization packet codecs.

pub use crate::wire::{
    AcknowledgementPayloadKind, CLIENT_INITIALIZATION_ACK_TYPE, CLIENT_INPUT_STATE_TYPE,
    CLIENT_PHASE_ONE_COMMON_IDENTITY_EVIDENCE_516_1687,
    CLIENT_PHASE_ONE_PROOF_ALGORITHM_EVIDENCE_516_1687, CLIENT_PHASE_ONE_TYPE,
    CLIENT_PHASE_ONE_WORLD_WORD_EVIDENCE_516_1687, CLIENT_PHASE_TWO_ACK_TYPE,
    CLIENT_VIEW_READY_TYPE, ClientAcknowledgement, ClientIdentityForm5161687,
    ClientInitializationResponse, ClientPhaseOne, ClientPhaseOneAuthorization5161687,
    ClientPhaseOneCommonIdentityEvidence5161687, ClientPhaseOneCommonIdentityFields5161687,
    ClientPhaseOneForm5161687, ClientPhaseOneGuestExtension5161687, ClientPhaseOnePayload5161687,
    ClientPhaseOneProofAlgorithmEvidence5161687, ClientPhaseOneServiceProof5161687,
    ClientPhaseOneSuffixProfile5161687, ClientPhaseOneWorldWordEvidence5161687, ClientPhaseTwoAck,
    DefaultInterfaceIdentityError, HandshakeRejection, HandshakeRejectionReason,
    IconDimensionControl, IconDimensions, IconLayoutMode, InterfaceDefinition,
    InterfaceDefinitionEncoding, InterfaceResourceSelection, NativeIconMode,
    PINNED_DEFAULT_INTERFACE_TOKEN_516_1687, PINNED_DEFAULT_INTERFACE_TOKEN_BYTES_516_1687,
    PhaseTwoFeatureFlags, SERVER_PHASE_THREE_TYPE, SERVER_PHASE_TWO_TYPE, ServerInformation,
    ServerInformation5161687, ServerInformationRemainder5161687, ServerInformationTail5161687,
    ServerInterfaceProfile5161687, ServerPhaseThree5161687, ServerPhaseTwo5161687, TickInterval,
    ViewLayout, ViewOverscan, decode_client_acknowledgement,
    decode_client_acknowledgement_with_limit, decode_client_initialization_response,
    decode_client_phase_one, decode_client_phase_one_form_516_1687,
    decode_client_phase_one_payload_516_1687, decode_handshake_rejection, decode_icon_dimensions,
    decode_interface_definition, decode_server_information, decode_server_information_516_1687,
    decode_server_information_remainder_516_1687, decode_server_information_tail_516_1687,
    decode_server_phase_three_516_1687, decode_server_phase_two_516_1687, decode_tick_interval,
    decode_view_layout, encode_client_acknowledgement_payload,
    encode_client_initialization_ack_payload, encode_client_phase_one_form_516_1687,
    encode_client_phase_one_payload_516_1687, encode_client_phase_two_ack_payload,
    encode_configured_server_information_516_1687, encode_handshake_rejection_payload,
    encode_icon_dimensions_payload, encode_interface_definition_payload,
    encode_pinned_default_server_information_516_1687, encode_server_information_516_1687,
    encode_server_information_payload, encode_server_information_remainder_516_1687,
    encode_server_information_tail_516_1687, encode_server_phase_three_516_1687,
    encode_server_phase_two_516_1687, encode_server_phase_two_with_extension_516_1687,
    decode_server_phase_two_extension_516_1687, encode_tick_interval_payload, encode_view_layout_payload,
};

/// Policy result for the receiver-validated common identity region of a
/// pinned 516.1687 phase-one packet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClientPhaseOneIdentityDecision5161687 {
    Accept,
    /// Stock DreamDaemon reports rejection reason 6 when this validation
    /// boundary fails. The protocol does not assign a broader account policy.
    RejectReasonSix,
}

/// Exact decoded material presented to server identity policy.
#[derive(Debug, Clone, Copy)]
pub struct ClientPhaseOneIdentityRequest5161687<'a> {
    pub form: &'a ClientPhaseOneForm5161687,
    pub common: Option<ClientPhaseOneCommonIdentityFields5161687>,
    pub service_proof: Option<ClientPhaseOneServiceProof5161687>,
}

impl<'a> ClientPhaseOneIdentityRequest5161687<'a> {
    #[must_use]
    pub fn from_form(form: &'a ClientPhaseOneForm5161687) -> Self {
        let common = match form {
            ClientPhaseOneForm5161687::NonGuest(value)
            | ClientPhaseOneForm5161687::GuestExtended { common: value, .. } => {
                value.common_identity_fields()
            }
        };
        Self {
            form,
            common,
            service_proof: common
                .map(|value| ClientPhaseOneServiceProof5161687::from_service_response(value.proof)),
        }
    }
}

/// Opaque material at the only statically closed identity-service boundary.
///
/// This deliberately excludes the adjacent world word, persistent token, and
/// guest extension: the pinned binaries do not prove that any of them are
/// inputs to the service proof.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClientPhaseOneOpaqueVerificationRequest5161687 {
    pub marker: u8,
    pub service_proof: ClientPhaseOneServiceProof5161687,
}

impl ClientPhaseOneForm5161687 {
    #[must_use]
    pub fn opaque_verification_request(
        &self,
    ) -> Option<ClientPhaseOneOpaqueVerificationRequest5161687> {
        let common = match self {
            Self::NonGuest(common) | Self::GuestExtended { common, .. } => common,
        };
        let fields = common.common_identity_fields()?;
        Some(ClientPhaseOneOpaqueVerificationRequest5161687 {
            marker: fields.proof_marker,
            service_proof: ClientPhaseOneServiceProof5161687::from_service_response(fields.proof),
        })
    }
}

/// Server-supplied validation policy for phase-one identity material.
///
/// RustyDream deliberately does not embed a retained client's proof bytes or
/// guess the still-unproven producer algorithm. Implementations can validate
/// against their own account/session service without exposing credentials to
/// the protocol codec. The verifier owns all principal/account mapping and any
/// challenge or service context; protocol code supplies only the strictly
/// decoded, losslessly reproducible wire form. `Accept` makes no identity
/// claim by itself. `RejectReasonSix` selects the observed stock failure class.
pub trait ClientPhaseOneIdentityVerifier5161687 {
    fn verify(
        &self,
        request: ClientPhaseOneIdentityRequest5161687<'_>,
    ) -> ClientPhaseOneIdentityDecision5161687;
}

/// Structurally decode phase one and apply caller-owned identity policy.
pub fn verify_client_phase_one_identity_516_1687(
    payload: &[u8],
    verifier: &dyn ClientPhaseOneIdentityVerifier5161687,
) -> Result<ClientPhaseOneForm5161687, crate::transport::DecodeError> {
    let form = decode_client_phase_one_form_516_1687(payload)?;
    match verifier.verify(ClientPhaseOneIdentityRequest5161687::from_form(&form)) {
        ClientPhaseOneIdentityDecision5161687::Accept => Ok(form),
        ClientPhaseOneIdentityDecision5161687::RejectReasonSix => {
            Err(crate::transport::DecodeError::InvalidInitializationPacket)
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InitializationSignal {
    PhaseTwo,
    PhaseThree,
    CacheFinalized,
    BootstrapControl,
    Complete,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InitializationStage {
    AwaitingPhaseTwo,
    AwaitingPhaseThree,
    AwaitingCacheFinalization,
    AwaitingBootstrapControl,
    AwaitingCompletion,
    Complete,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InitializationOrderError {
    pub stage: InitializationStage,
    pub signal: InitializationSignal,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InitializationControlState {
    stage: InitializationStage,
}

impl Default for InitializationControlState {
    fn default() -> Self {
        Self {
            stage: InitializationStage::AwaitingPhaseTwo,
        }
    }
}

impl InitializationControlState {
    pub const fn stage(self) -> InitializationStage {
        self.stage
    }
    pub fn apply(&mut self, signal: InitializationSignal) -> Result<(), InitializationOrderError> {
        let next = match (self.stage, signal) {
            (InitializationStage::AwaitingPhaseTwo, InitializationSignal::PhaseTwo) => {
                InitializationStage::AwaitingPhaseThree
            }
            (InitializationStage::AwaitingPhaseThree, InitializationSignal::PhaseThree) => {
                InitializationStage::AwaitingCacheFinalization
            }
            (
                InitializationStage::AwaitingCacheFinalization,
                InitializationSignal::CacheFinalized,
            ) => InitializationStage::AwaitingBootstrapControl,
            (
                InitializationStage::AwaitingBootstrapControl,
                InitializationSignal::BootstrapControl,
            ) => InitializationStage::AwaitingCompletion,
            (InitializationStage::AwaitingCompletion, InitializationSignal::Complete) => {
                InitializationStage::Complete
            }
            _ => {
                return Err(InitializationOrderError {
                    stage: self.stage,
                    signal,
                });
            }
        };
        self.stage = next;
        Ok(())
    }
}

/// Latest scheduler timing installed by server `0x0037`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TickTimingState {
    current: Option<TickInterval>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IconDimensionState {
    pub wire: IconDimensions,
    pub effective_width: u16,
    pub effective_height: u16,
    pub render_stride: u16,
    pub maximum_extent: u16,
    pub layout: IconLayoutMode,
    pub native_icon_mode: NativeIconMode,
}

impl IconDimensionState {
    pub const fn from_wire(wire: IconDimensions) -> Self {
        let width = if wire.width == 0 { 32 } else { wire.width };
        let height = if wire.height == 0 { 32 } else { wire.height };
        let layout = wire.control.layout();
        let special = matches!(
            layout,
            IconLayoutMode::WidthStrideMode1 | IconLayoutMode::WidthStrideMode2
        );
        Self {
            wire,
            effective_width: width,
            effective_height: height,
            render_stride: if special { width } else { height },
            maximum_extent: if special || width >= height {
                width
            } else {
                height
            },
            layout,
            native_icon_mode: wire.control.native_icon_mode(),
        }
    }

    pub const fn native_icons(self) -> bool {
        self.wire.control.native_icons()
    }
}

impl TickTimingState {
    pub const fn current(self) -> Option<TickInterval> {
        self.current
    }

    pub const fn effective_milliseconds(self) -> Option<u32> {
        match self.current {
            Some(interval) => Some(interval.effective_milliseconds()),
            None => None,
        }
    }

    pub fn apply(&mut self, interval: TickInterval) {
        self.current = Some(interval);
    }
}

/// Combine the three 15-bit C-runtime `rand()` results used by pinned
/// byondcore.dll to construct the process-scoped `0x0072` instance word.
///
/// This is the exact post-RNG assembly at VA `0x1029fb6b..0x1029fb8b`:
/// `((a << 12 | b) << 12 | c) & 0x7fff_ffff`. It intentionally does not
/// pretend to reproduce the external UCRT RNG state from a capture.
pub const fn compose_server_instance_word_516_1687(outputs: [u16; 3]) -> Option<u32> {
    if outputs[0] > 0x7fff || outputs[1] > 0x7fff || outputs[2] > 0x7fff {
        return None;
    }
    Some((((outputs[0] as u32) << 12 | outputs[1] as u32) << 12 | outputs[2] as u32) & 0x7fff_ffff)
}

/// Exact seed mixed immediately before the final instance-word RNG sequence.
/// Static tracing proves wrapping addition of CRT `clock()` and an earlier
/// three-`rand()` composition, followed by `srand(seed)` and one discarded
/// warm-up `rand()` call.
pub const fn server_instance_reseed_516_1687(
    clock_ticks: u32,
    preliminary_outputs: [u16; 3],
) -> Option<u32> {
    match compose_server_instance_word_516_1687(preliminary_outputs) {
        Some(mixed) => Some(clock_ticks.wrapping_add(mixed)),
        None => None,
    }
}
