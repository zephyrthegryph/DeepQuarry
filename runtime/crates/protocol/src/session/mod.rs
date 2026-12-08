//! I/O-free state management for a BYOND interactive connection.
//!
//! Transport code is responsible for decrypting a frame and supplies its
//! sequence, kind and plaintext payload to [`ConnectionState::accept_packet`].
//! Keeping socket I/O and framing out of this module makes state transitions
//! deterministic and straightforward to test.

mod phase;
mod policy;

pub use phase::{InitializationProgress, SessionPhase};
pub use policy::{
    FailureDisposition, IDLE_DEADLINE_LAYER_516_1687, IDLE_TIMEOUT_EVIDENCE_516_1687,
    IdleDeadlineLayer, IdleTimeoutEvidence, OBSERVED_IDLE_BEHAVIOR_516_1687,
    ObservedHandshakeVersionVariant, ObservedIdleBehavior, PriorConnectionEnding, ProtocolFailure,
    RECONNECT_SEMANTICS_516_1687, ReconnectSemantics, application_idle_deadline_ms_516_1687,
    observed_handshake_version_variant, official_516_1687_failure_disposition,
    reconnect_after_516_1687,
};

#[cfg(test)]
use crate::typed_value::ClientTypedValue;
use crate::{
    codec::WireDecode,
    initialization::{
        ClientPhaseOneIdentityDecision5161687, ClientPhaseOneIdentityVerifier5161687,
        decode_client_acknowledgement, decode_client_phase_one_form_516_1687,
    },
    input::{ClientCommand, InputState, ViewReady},
    packet::{
        ClientQuit, decode_client_quit, decode_client_topic_request,
        kind::client::{
            ALERT_REPLY as CLIENT_ALERT_REPLY_TYPE,
            INITIALIZATION_ACK as CLIENT_INITIALIZATION_ACK_TYPE,
            INPUT_STATE as CLIENT_INPUT_STATE_TYPE, INVOKE_VERB as CLIENT_INVOKE_VERB_TYPE,
            PHASE_ONE as CLIENT_PHASE_ONE_TYPE, PHASE_TWO_ACK as CLIENT_PHASE_TWO_ACK_TYPE,
            PROMPT_REPLY as CLIENT_PROMPT_REPLY_TYPE, QUIT as CLIENT_QUIT_TYPE,
            SELECT_RESOURCE as CLIENT_RESOURCE_REGISTRATION_TYPE,
            STAT_PANEL_SELECTION as CLIENT_STAT_PANEL_SELECTION_TYPE, TOPIC as CLIENT_TOPIC_TYPE,
            VIEW_READY as CLIENT_VIEW_READY_TYPE,
        },
    },
    resources::{
        RESOURCE_EXCHANGE_TYPE, ResourceRequest, decode_client_resource_registration,
        decode_resource_complete, decode_resource_request,
    },
    transport::{ClientSequenceState, DecodeError},
    typed_value::{
        ClientCidNamespaceState, ClientCidTarget, ClientReferenceClassMask,
        ClientReferenceRegistry, ClientTypedValueSemantic, OwnedClientTypedValue,
    },
    ui::{AlertReply, PromptReply, StatPanelSelection},
};
use std::{error::Error, fmt};

/// A semantic action produced by a valid client packet.
///
/// Payload-bearing variants own their data so callers can queue actions after
/// releasing a network receive buffer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SessionAction {
    ClientPhaseOne {
        payload: Vec<u8>,
    },
    ClientPhaseTwoAcknowledged {
        payload: AcknowledgementPayload,
    },
    InitializationSignal(InitializationSignal),
    /// The client completed initialization. Resource-free worlds transition
    /// on the ordinary `0x000c` control packet and have no initial selection.
    CompleteInitialization {
        registration: Option<u32>,
    },
    SelectResource {
        registration: u32,
    },
    /// One `0x003c` naming several registrations (DreamDaemon answers with one `resources` bundle holding them all: the
    /// FluffStation login's second selection names 15). The first is the selected registration later requests bind to.
    SelectResources {
        registrations: Vec<u32>,
    },
    RequestResource {
        registration: u32,
        request: ResourceRequest,
    },
    ResourceComplete {
        registration: u32,
        resource_id: u32,
    },
    /// The client pulls an `output(file, control)` transfer's content (DreamDaemon: one part after the metadata).
    RequestOutputFile {
        request: ResourceRequest,
    },
    /// The client has the `output(file, control)` file (DreamDaemon's capture: `89b4d6a0 ffffffff 01` for
    /// `typing_indicator.html`, cached); the transfer is over.
    OutputFileComplete {
        resource_id: u32,
    },
    InvokeVerb {
        verb_index: u16,
        arguments: Vec<OwnedClientTypedValue>,
    },
    Movement {
        direction: crate::input::MovementDirection,
    },
    /// A proven mouse-command envelope whose internal typed values have not
    /// yet been assigned capture-backed semantics.
    Mouse {
        command_reference: u16,
        operation: crate::input::MouseOperation,
        target_reference_kind: u8,
        target_reference_payload: u32,
        values: Vec<OwnedClientTypedValue>,
    },
    PromptReply {
        prompt_id: u32,
        value: OwnedClientTypedValue,
    },
    AlertReply {
        prompt_id: u32,
        button: Vec<u8>,
    },
    StatPanelSelection {
        panel_index: u16,
        generation: u8,
        panel_name: Vec<u8>,
    },
    Topic {
        topic: Vec<u8>,
    },
    ActiveControl {
        kind: u16,
        payload: Vec<u8>,
    },
    Quit(ClientQuit),
}

impl SessionAction {
    #[must_use]
    pub const fn mouse_target_reference(&self) -> Option<crate::input::MouseTargetReference> {
        match self {
            Self::Mouse {
                target_reference_kind,
                target_reference_payload,
                ..
            } => Some(crate::input::MouseTargetReference {
                kind: *target_reference_kind,
                payload: *target_reference_payload,
            }),
            _ => None,
        }
    }

    #[must_use]
    pub const fn official_mouse_proc_516_1687(
        &self,
    ) -> Option<crate::input::OfficialMouseProc5161687> {
        match self {
            Self::Mouse { operation, .. } => operation.official_receiver_proc_516_1687(),
            _ => None,
        }
    }

    /// Receiver-proven positional DM argument view for Click, DblClick,
    /// MouseUp, and MouseDown. Missing indices become DM null at invocation;
    /// values beyond the three-argument proc signature are ignored.
    #[must_use]
    pub fn official_mouse_argument_516_1687(
        &self,
        argument_index: usize,
    ) -> Option<&OwnedClientTypedValue> {
        if argument_index >= 3
            || !matches!(
                self.official_mouse_proc_516_1687(),
                Some(
                    crate::input::OfficialMouseProc5161687::Click
                        | crate::input::OfficialMouseProc5161687::DblClick
                        | crate::input::OfficialMouseProc5161687::MouseUp
                        | crate::input::OfficialMouseProc5161687::MouseDown
                )
            )
        {
            return None;
        }
        self.generic_value(argument_index)
    }

    /// Return a generic client value by its wire-order index for every action
    /// that carries the shared five-tag value grammar.
    #[must_use]
    pub fn generic_value(&self, value_index: usize) -> Option<&OwnedClientTypedValue> {
        match self {
            Self::InvokeVerb { arguments, .. }
            | Self::Mouse {
                values: arguments, ..
            } => arguments.get(value_index),
            Self::PromptReply { value, .. } if value_index == 0 => Some(value),
            _ => None,
        }
    }

    #[must_use]
    pub fn mouse_reference_roles(&self) -> Option<crate::input::MouseReferenceRoles> {
        let Self::Mouse {
            operation, values, ..
        } = self
        else {
            return None;
        };
        let borrowed = values
            .iter()
            .map(OwnedClientTypedValue::as_borrowed)
            .collect::<Vec<_>>();
        crate::input::mouse_reference_roles(*operation, &borrowed)
    }

    #[must_use]
    pub fn resolve_mouse_source(
        &self,
        namespaces: &ClientCidNamespaceState,
    ) -> Option<ClientCidTarget> {
        let crate::input::MouseReferenceRoles::SourceHeaderAndTargetValue { .. } =
            self.mouse_reference_roles()?
        else {
            return None;
        };
        self.resolve_mouse_primary_target(namespaces)
    }

    /// Resolve the fixed mouse-header CID through the proven connection-local
    /// kind-1 table mirror. For one-target operations this is the proc target; for
    /// two-target producers it is the source.
    #[must_use]
    pub fn resolve_mouse_primary_target(
        &self,
        namespaces: &ClientCidNamespaceState,
    ) -> Option<ClientCidTarget> {
        namespaces.resolve_mouse_target(self.mouse_target_reference()?)
    }

    #[must_use]
    pub fn resolve_mouse_target(
        &self,
        namespaces: &ClientCidNamespaceState,
    ) -> Option<ClientCidTarget> {
        match self.mouse_reference_roles()? {
            crate::input::MouseReferenceRoles::TargetHeader => {
                self.resolve_mouse_primary_target(namespaces)
            }
            crate::input::MouseReferenceRoles::SourceHeaderAndTargetValue {
                target_value_index,
            } => self.resolve_client_cid(target_value_index, namespaces),
        }
    }

    /// Resolve a tag-3 value against the stock client CID tables mirrored by
    /// `ConnectionProtocolState`. For mouse actions `argument_index` is the
    /// encoded typed-value index; source/target role ordering remains a
    /// separate mouse-policy concern.
    #[must_use]
    pub fn resolve_client_cid(
        &self,
        argument_index: usize,
        namespaces: &ClientCidNamespaceState,
    ) -> Option<ClientCidTarget> {
        let value = self.generic_value(argument_index)?;
        let ClientTypedValueSemantic::Reference(reference) = value.semantic() else {
            return None;
        };
        namespaces.resolve(reference)
    }

    /// Resolve a generic tag-3 value carried by a verb, prompt, or mouse action
    /// through the server's per-connection client-visible registry.
    /// Declaration metadata supplies `accepted`; this method never falls back
    /// to lifecycle references or label matching.
    #[must_use]
    pub fn resolve_reference<'r, T>(
        &self,
        argument_index: usize,
        accepted: ClientReferenceClassMask,
        registry: &'r ClientReferenceRegistry<T>,
    ) -> Option<&'r T> {
        let value = self.generic_value(argument_index)?;
        let ClientTypedValueSemantic::Reference(reference) = value.semantic() else {
            return None;
        };
        registry.resolve(reference, accepted)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InitializationSignal {
    ViewReady {
        payload: Vec<u8>,
        typed: Option<ViewReady>,
    },
    InputState {
        payload: Vec<u8>,
        typed: Option<InputState>,
    },
    InitializationAcknowledged {
        payload: AcknowledgementPayload,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AcknowledgementPayload {
    Canonical,
    IgnoredExtension(Vec<u8>),
}

impl AcknowledgementPayload {
    fn from_wire(payload: &[u8]) -> Self {
        if payload.is_empty() {
            Self::Canonical
        } else {
            Self::IgnoredExtension(payload.to_vec())
        }
    }
}

/// A decrypted client packet at the session boundary.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InboundPacket<'a> {
    pub sequence: u16,
    pub kind: u16,
    pub payload: &'a [u8],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SessionError {
    Decode(DecodeError),
    WrongSequence { expected: u16, received: u16 },
    UnexpectedPacket { phase: SessionPhase, kind: u16 },
    ResourceRegistrationOutOfRange { registration: u32, count: u32 },
    ResourceRequestBeforeSelection,
    PhaseOneIdentityRejectedReasonSix,
}

impl fmt::Display for SessionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Decode(error) => error.fmt(f),
            Self::WrongSequence { expected, received } => write!(
                f,
                "wrong client sequence: expected {expected:#06x}, received {received:#06x}"
            ),
            Self::UnexpectedPacket { phase, kind } => {
                write!(f, "unexpected packet {kind:#06x} during {phase:?}")
            }
            Self::ResourceRegistrationOutOfRange {
                registration,
                count,
            } => write!(
                f,
                "resource registration {registration} is outside advertised count {count}"
            ),
            Self::ResourceRequestBeforeSelection => {
                f.write_str("resource request received before resource registration selection")
            }
            Self::PhaseOneIdentityRejectedReasonSix => {
                f.write_str("phase-one identity policy rejected the client (reason 6)")
            }
        }
    }
}

impl Error for SessionError {}

impl From<DecodeError> for SessionError {
    fn from(value: DecodeError) -> Self {
        Self::Decode(value)
    }
}

/// Stateful validation for one interactive connection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConnectionState {
    phase: SessionPhase,
    sequences: ClientSequenceState,
    initialization: InitializationProgress,
    resource_registration_count: u32,
    selected_resource: Option<u32>,
    /// The resource ids of `output(file, control)` transfers the server announced and the client has not completed: their
    /// `0x009f` requests and completions carry the id alone, with no selection before them.
    output_files: Vec<u32>,
    latest_view_ready: Option<Vec<u8>>,
    latest_input_state: Option<Vec<u8>>,
}

impl ConnectionState {
    /// Begin immediately after the interactive handshake established the
    /// client's first encrypted-frame sequence.
    pub const fn new(first_sequence: u16, resource_registration_count: u32) -> Self {
        Self {
            phase: SessionPhase::AwaitPhaseOne,
            sequences: ClientSequenceState::new(first_sequence),
            initialization: InitializationProgress::new(),
            resource_registration_count,
            selected_resource: None,
            output_files: Vec::new(),
            latest_view_ready: None,
            latest_input_state: None,
        }
    }

    pub const fn phase(&self) -> SessionPhase {
        self.phase
    }

    pub const fn expected_sequence(&self) -> u16 {
        self.sequences.expected()
    }

    pub const fn initialization(&self) -> InitializationProgress {
        self.initialization
    }

    pub const fn selected_resource(&self) -> Option<u32> {
        self.selected_resource
    }

    pub fn latest_view_ready(&self) -> Option<&[u8]> {
        self.latest_view_ready.as_deref()
    }

    pub fn latest_input_state(&self) -> Option<&[u8]> {
        self.latest_input_state.as_deref()
    }

    /// Latest exact-width `0x000b` profile, if the retained signal had the
    /// statically proven four-byte shape. Presence, rather than its opaque
    /// contents, is what affects initialization progress.
    pub fn latest_view_ready_profile(&self) -> Option<ViewReady> {
        self.latest_view_ready
            .as_deref()
            .and_then(|payload| ViewReady::decode_exact(payload).ok())
    }

    /// Latest exact-width `0x000d` profile, if the retained signal had the
    /// statically proven two-byte shape. These bytes are not live key or
    /// movement state; their individual meanings remain unproven.
    pub fn latest_input_profile(&self) -> Option<InputState> {
        self.latest_input_state
            .as_deref()
            .and_then(|payload| InputState::decode_exact(payload).ok())
    }

    /// Validate sequence and session phase, then decode the packet into an
    /// owned semantic action. A sequence is consumed once framing and sequence
    /// validation succeed, even if its semantic payload is rejected.
    pub fn accept_packet(
        &mut self,
        packet: InboundPacket<'_>,
    ) -> Result<SessionAction, SessionError> {
        let InboundPacket {
            sequence,
            kind,
            payload,
        } = packet;
        let expected = self.sequences.expected();
        if sequence != expected {
            return Err(SessionError::WrongSequence {
                expected,
                received: sequence,
            });
        }
        self.sequences.validate_and_advance(sequence)?;
        self.accept_packet_body(kind, payload, None)
    }

    /// Validate a packet while applying caller-owned phase-one identity
    /// policy. The verifier is consulted only in `AwaitPhaseOne` after strict
    /// structural decoding; a rejection consumes the validated sequence just
    /// like other semantic failures.
    pub fn accept_packet_with_phase_one_verifier(
        &mut self,
        packet: InboundPacket<'_>,
        verifier: &dyn ClientPhaseOneIdentityVerifier5161687,
    ) -> Result<SessionAction, SessionError> {
        let expected = self.sequences.expected();
        if packet.sequence != expected {
            return Err(SessionError::WrongSequence {
                expected,
                received: packet.sequence,
            });
        }
        self.sequences.validate_and_advance(packet.sequence)?;
        self.accept_packet_body(packet.kind, packet.payload, Some(verifier))
    }

    fn accept_packet_body(
        &mut self,
        kind: u16,
        payload: &[u8],
        verifier: Option<&dyn ClientPhaseOneIdentityVerifier5161687>,
    ) -> Result<SessionAction, SessionError> {
        match self.phase {
            SessionPhase::AwaitPhaseOne => self.accept_phase_one(kind, payload, verifier),
            SessionPhase::AwaitPhaseTwoAck => self.accept_phase_two_ack(kind, payload),
            SessionPhase::Initializing => self.accept_initialization(kind, payload),
            SessionPhase::AwaitResourceRegistration => {
                self.accept_initial_resource_registration(kind, payload)
            }
            SessionPhase::Active => self.accept_active(kind, payload),
            SessionPhase::Closing => Err(self.unexpected(kind)),
        }
    }

    /// Enter closing state after the server elects to disconnect (for example
    /// after a checksum error detected by the transport layer).
    pub fn begin_close(&mut self) {
        self.phase = SessionPhase::Closing;
    }

    /// Extend the registration range when a running world produces a new
    /// `browse_rsc()` resource after initialization. The caller must emit the
    /// matching server cache/name records before the client can select it.
    /// The server sent `output(file, control)` metadata for `resource_id` (`##action=output_file`): the client answers with a
    /// part request or, when it has the file, a completion, both by that id ([`SessionAction::RequestOutputFile`],
    /// [`SessionAction::OutputFileComplete`]).
    pub fn expect_output_file(&mut self, resource_id: u32) {
        if !self.output_files.contains(&resource_id) {
            self.output_files.push(resource_id);
        }
    }

    pub fn extend_resource_registrations(&mut self, additional: u32) -> bool {
        let Some(count) = self.resource_registration_count.checked_add(additional) else {
            return false;
        };
        self.resource_registration_count = count;
        true
    }

    /// A `0x009f` naming an announced `output(file, control)` transfer (its id is the payload's first word).
    fn output_file_payload(&self, payload: &[u8]) -> bool {
        payload.len() >= 4
            && self
                .output_files
                .contains(&u32::from_le_bytes(payload[..4].try_into().expect("length checked")))
    }

    fn accept_phase_one(
        &mut self,
        kind: u16,
        payload: &[u8],
        verifier: Option<&dyn ClientPhaseOneIdentityVerifier5161687>,
    ) -> Result<SessionAction, SessionError> {
        if kind != CLIENT_PHASE_ONE_TYPE {
            return Err(self.unexpected(kind));
        }
        let form = decode_client_phase_one_form_516_1687(payload)?;
        if verifier.is_some_and(|verifier| {
            verifier.verify(
                crate::initialization::ClientPhaseOneIdentityRequest5161687::from_form(&form),
            ) == ClientPhaseOneIdentityDecision5161687::RejectReasonSix
        }) {
            return Err(SessionError::PhaseOneIdentityRejectedReasonSix);
        }
        self.phase = SessionPhase::AwaitPhaseTwoAck;
        Ok(SessionAction::ClientPhaseOne {
            payload: payload.to_vec(),
        })
    }

    fn accept_phase_two_ack(
        &mut self,
        kind: u16,
        payload: &[u8],
    ) -> Result<SessionAction, SessionError> {
        if kind != CLIENT_PHASE_TWO_ACK_TYPE {
            return Err(self.unexpected(kind));
        }
        decode_client_acknowledgement(payload)?;
        // Empty and 1/256-byte opaque payloads were all accepted by 516.1687.
        self.phase = SessionPhase::Initializing;
        Ok(SessionAction::ClientPhaseTwoAcknowledged {
            payload: AcknowledgementPayload::from_wire(payload),
        })
    }

    fn accept_initialization(
        &mut self,
        kind: u16,
        payload: &[u8],
    ) -> Result<SessionAction, SessionError> {
        if kind == 0x0077 {
            return Ok(SessionAction::ActiveControl {
                kind,
                payload: payload.to_vec(),
            });
        }
        let signal = match kind {
            CLIENT_VIEW_READY_TYPE => {
                let typed = ViewReady::decode_exact(payload).ok();
                self.latest_view_ready = Some(payload.to_vec());
                self.initialization.record_view_ready();
                InitializationSignal::ViewReady {
                    payload: payload.to_vec(),
                    typed,
                }
            }
            CLIENT_INPUT_STATE_TYPE => {
                let typed = InputState::decode_exact(payload).ok();
                self.latest_input_state = Some(payload.to_vec());
                self.initialization.record_input_state();
                InitializationSignal::InputState {
                    payload: payload.to_vec(),
                    typed,
                }
            }
            CLIENT_INITIALIZATION_ACK_TYPE => {
                decode_client_acknowledgement(payload)?;
                self.initialization.record_acknowledgement();
                self.phase = SessionPhase::AwaitResourceRegistration;
                InitializationSignal::InitializationAcknowledged {
                    payload: AcknowledgementPayload::from_wire(payload),
                }
            }
            _ => return Err(self.unexpected(kind)),
        };
        Ok(SessionAction::InitializationSignal(signal))
    }

    fn accept_initial_resource_registration(
        &mut self,
        kind: u16,
        payload: &[u8],
    ) -> Result<SessionAction, SessionError> {
        if self.resource_registration_count == 0 && kind == 0x000c {
            self.phase = SessionPhase::Active;
            return Ok(SessionAction::CompleteInitialization { registration: None });
        }
        if kind != CLIENT_RESOURCE_REGISTRATION_TYPE {
            // A client with no resource to select goes straight to active traffic: in
            // `official-516.1687-interactive-matrix.json` the prompt reply `0x0062` follows `0x0018` with no `0x000c` or
            // registration, and the login and verb captures send nothing more. Initialization is complete without a
            // selected registration; the packet is handled as an active one.
            self.phase = SessionPhase::Active;
            return self.accept_active(kind, payload);
        }
        if payload.len() > 4 {
            // Several at once completes initialization the same way; the selection is handled as an active one.
            self.phase = SessionPhase::Active;
            return self.accept_active(kind, payload);
        }
        let registration = self.decode_registration(payload)?;
        self.selected_resource = Some(registration);
        self.phase = SessionPhase::Active;
        Ok(SessionAction::CompleteInitialization {
            registration: Some(registration),
        })
    }

    fn accept_active(&mut self, kind: u16, payload: &[u8]) -> Result<SessionAction, SessionError> {
        match kind {
            CLIENT_VIEW_READY_TYPE => {
                ViewReady::decode_exact(payload)
                    .map_err(|_| DecodeError::InvalidInitializationPacket)?;
                self.latest_view_ready = Some(payload.to_vec());
                Ok(SessionAction::ActiveControl {
                    kind,
                    payload: payload.to_vec(),
                })
            }
            CLIENT_QUIT_TYPE => {
                let quit = decode_client_quit(payload)?;
                self.phase = SessionPhase::Closing;
                Ok(SessionAction::Quit(quit))
            }
            CLIENT_RESOURCE_REGISTRATION_TYPE if payload.len() > 4 => {
                if payload.len() % 4 != 0 {
                    return Err(DecodeError::InvalidInitializationPacket.into());
                }
                let registrations = payload
                    .chunks_exact(4)
                    .map(|word| self.decode_registration(word))
                    .collect::<Result<Vec<_>, _>>()?;
                self.selected_resource = registrations.first().copied();
                Ok(SessionAction::SelectResources { registrations })
            }
            CLIENT_RESOURCE_REGISTRATION_TYPE => {
                let registration = self.decode_registration(payload)?;
                self.selected_resource = Some(registration);
                Ok(SessionAction::SelectResource { registration })
            }
            RESOURCE_EXCHANGE_TYPE if self.output_file_payload(payload) => {
                if payload.len() == 9 {
                    let complete = decode_resource_complete(payload)?;
                    self.output_files.retain(|id| *id != complete.resource_id);
                    return Ok(SessionAction::OutputFileComplete {
                        resource_id: complete.resource_id,
                    });
                }
                let request = decode_resource_request(payload)?
                    .validate_516_1687()
                    .map_err(|_| DecodeError::InvalidInitializationPacket)?;
                Ok(SessionAction::RequestOutputFile { request })
            }
            RESOURCE_EXCHANGE_TYPE => {
                if payload.len() == 9 {
                    let complete = decode_resource_complete(payload)?;
                    let registration = self
                        .selected_resource
                        .ok_or(SessionError::ResourceRequestBeforeSelection)?;
                    return Ok(SessionAction::ResourceComplete {
                        registration,
                        resource_id: complete.resource_id,
                    });
                }
                let request = decode_resource_request(payload)?;
                let request = request
                    .validate_516_1687()
                    .map_err(|_| DecodeError::InvalidInitializationPacket)?;
                let registration = self
                    .selected_resource
                    .ok_or(SessionError::ResourceRequestBeforeSelection)?;
                Ok(SessionAction::RequestResource {
                    registration,
                    request,
                })
            }
            CLIENT_INVOKE_VERB_TYPE => {
                let command = ClientCommand::decode_exact(payload)
                    .map_err(|_| DecodeError::InvalidInitializationPacket)?;
                match command {
                    ClientCommand::Movement(command) => Ok(SessionAction::Movement {
                        direction: command.direction(),
                    }),
                    ClientCommand::Mouse(command) => Ok(SessionAction::Mouse {
                        command_reference: command.command_reference,
                        operation: command.operation_kind(),
                        target_reference_kind: command.target_reference_kind,
                        target_reference_payload: command.target_reference_payload,
                        values: command
                            .typed_values()
                            .map_err(|_| DecodeError::InvalidInitializationPacket)?
                            .into_iter()
                            .map(OwnedClientTypedValue::from)
                            .collect(),
                    }),
                    ClientCommand::Verb(invocation) => Ok(SessionAction::InvokeVerb {
                        verb_index: invocation.verb_index,
                        arguments: invocation
                            .arguments
                            .into_iter()
                            .map(OwnedClientTypedValue::from)
                            .collect(),
                    }),
                }
            }
            CLIENT_TOPIC_TYPE => {
                let topic = decode_client_topic_request(payload)?;
                Ok(SessionAction::Topic {
                    topic: topic.topic.to_vec(),
                })
            }
            CLIENT_PROMPT_REPLY_TYPE => {
                let reply = PromptReply::decode_exact(payload)
                    .map_err(|_| DecodeError::InvalidInitializationPacket)?;
                Ok(SessionAction::PromptReply {
                    prompt_id: reply.prompt_id,
                    value: OwnedClientTypedValue::from(
                        reply
                            .typed_value()
                            .map_err(|_| DecodeError::InvalidInitializationPacket)?,
                    ),
                })
            }
            CLIENT_ALERT_REPLY_TYPE => {
                let reply = AlertReply::decode_exact(payload)
                    .map_err(|_| DecodeError::InvalidInitializationPacket)?;
                Ok(SessionAction::AlertReply {
                    prompt_id: reply.prompt_id,
                    button: reply.button.to_vec(),
                })
            }
            CLIENT_STAT_PANEL_SELECTION_TYPE => {
                let selection = StatPanelSelection::decode_exact(payload)
                    .map_err(|_| DecodeError::InvalidInitializationPacket)?;
                Ok(SessionAction::StatPanelSelection {
                    panel_index: selection.panel_index,
                    generation: selection.generation,
                    panel_name: selection.panel_name.to_vec(),
                })
            }
            // Dream Seeker reports embedded browser control metadata through
            // 0x00a9 while TGUI documents initialize (for example the
            // capture-backed `lobby_browser\0\0\0\0\0\0\x01` form). It is
            // client UI state, not an invalid command, and rejecting it tears
            // down the connection before the browser can send its ready Topic.
            0x000c | 0x0073 | 0x00a9 => Ok(SessionAction::ActiveControl {
                kind,
                payload: payload.to_vec(),
            }),
            _ => Err(self.unexpected(kind)),
        }
    }

    fn decode_registration(&self, payload: &[u8]) -> Result<u32, SessionError> {
        let registration = decode_client_resource_registration(payload)?;
        if registration >= self.resource_registration_count {
            return Err(SessionError::ResourceRegistrationOutOfRange {
                registration,
                count: self.resource_registration_count,
            });
        }
        Ok(registration)
    }

    const fn unexpected(&self, kind: u16) -> SessionError {
        SessionError::UnexpectedPacket {
            phase: self.phase,
            kind,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        resources::encode_client_resource_registration_payload,
        transport::advance_interactive_sequence,
    };

    fn send(
        state: &mut ConnectionState,
        sequence: &mut u16,
        kind: u16,
        payload: &[u8],
    ) -> Result<SessionAction, SessionError> {
        let result = state.accept_packet(InboundPacket {
            sequence: *sequence,
            kind,
            payload,
        });
        *sequence = advance_interactive_sequence(*sequence);
        result
    }

    fn canonical_phase_one() -> [u8; 50] {
        let mut payload = [0; 50];
        payload[44] = 0x16;
        payload
    }

    struct ProofMarkerVerifier(u8);

    impl ClientPhaseOneIdentityVerifier5161687 for ProofMarkerVerifier {
        fn verify(
            &self,
            request: crate::initialization::ClientPhaseOneIdentityRequest5161687<'_>,
        ) -> ClientPhaseOneIdentityDecision5161687 {
            if request
                .common
                .is_some_and(|fields| fields.proof_marker == self.0)
            {
                ClientPhaseOneIdentityDecision5161687::Accept
            } else {
                ClientPhaseOneIdentityDecision5161687::RejectReasonSix
            }
        }
    }

    #[test]
    fn caller_owned_phase_one_verifier_controls_reason_six_boundary() {
        let payload = canonical_phase_one();
        let mut rejected = ConnectionState::new(7, 0);
        assert_eq!(
            rejected.accept_packet_with_phase_one_verifier(
                InboundPacket {
                    sequence: 7,
                    kind: CLIENT_PHASE_ONE_TYPE,
                    payload: &payload,
                },
                &ProofMarkerVerifier(1),
            ),
            Err(SessionError::PhaseOneIdentityRejectedReasonSix)
        );
        assert_eq!(rejected.phase(), SessionPhase::AwaitPhaseOne);
        assert_eq!(
            rejected.expected_sequence(),
            advance_interactive_sequence(7)
        );

        let mut accepted = ConnectionState::new(7, 0);
        assert!(
            accepted
                .accept_packet_with_phase_one_verifier(
                    InboundPacket {
                        sequence: 7,
                        kind: CLIENT_PHASE_ONE_TYPE,
                        payload: &payload,
                    },
                    &ProofMarkerVerifier(0),
                )
                .is_ok()
        );
        assert_eq!(accepted.phase(), SessionPhase::AwaitPhaseTwoAck);
    }

    #[test]
    fn session_actions_resolve_only_registered_class_compatible_references() {
        use crate::typed_value::{ClientReferenceKey, ClientReferenceObjectClass};

        let action = SessionAction::InvokeVerb {
            verb_index: 4,
            arguments: vec![OwnedClientTypedValue::TaggedThree {
                first: 3,
                second: 9,
                trailing: b"target".to_vec(),
            }],
        };
        let mut registry = ClientReferenceRegistry::default();
        registry
            .register(
                ClientReferenceKey { kind: 3, index: 9 },
                ClientReferenceObjectClass::Obj,
                44_u64,
            )
            .unwrap();
        assert_eq!(
            action.resolve_reference(0, ClientReferenceClassMask::OBJ, &registry),
            Some(&44)
        );
        assert_eq!(
            action.resolve_reference(0, ClientReferenceClassMask::MOB, &registry),
            None
        );
        assert_eq!(
            action.resolve_reference(1, ClientReferenceClassMask::ALL_ATOMS, &registry),
            None
        );

        let prompt = SessionAction::PromptReply {
            prompt_id: 7,
            value: OwnedClientTypedValue::TaggedThree {
                first: 3,
                second: 9,
                trailing: b"target".to_vec(),
            },
        };
        assert_eq!(
            prompt.resolve_reference(0, ClientReferenceClassMask::OBJ, &registry),
            Some(&44)
        );

        let mouse = SessionAction::Mouse {
            command_reference: 1,
            operation: crate::input::MouseOperation::Click,
            target_reference_kind: 0,
            target_reference_payload: 0,
            values: vec![OwnedClientTypedValue::TaggedThree {
                first: 3,
                second: 9,
                trailing: b"target".to_vec(),
            }],
        };
        assert_eq!(
            mouse.resolve_reference(0, ClientReferenceClassMask::OBJ, &registry),
            Some(&44)
        );
        assert_eq!(
            mouse.resolve_reference(0, ClientReferenceClassMask::AREA, &registry),
            None
        );
    }

    #[test]
    fn every_shared_generic_value_form_is_available_to_server_policy() {
        let action = SessionAction::InvokeVerb {
            verb_index: 4,
            arguments: vec![
                OwnedClientTypedValue::TaggedZero {
                    discriminator: 7,
                    scalar_bits: 0x1234_5678,
                },
                OwnedClientTypedValue::NumberBits(1.5_f32.to_bits()),
                OwnedClientTypedValue::Text(b"label".to_vec()),
                OwnedClientTypedValue::TaggedThree {
                    first: 1,
                    second: 9,
                    trailing: b"target".to_vec(),
                },
                OwnedClientTypedValue::TaggedFour(b"alternate".to_vec()),
            ],
        };

        assert!(matches!(
            action.generic_value(0).map(OwnedClientTypedValue::semantic),
            Some(ClientTypedValueSemantic::Scalar {
                discriminator: 7,
                scalar_bits: 0x1234_5678
            })
        ));
        assert!(matches!(
            action.generic_value(1).map(OwnedClientTypedValue::semantic),
            Some(ClientTypedValueSemantic::NumberBits(_))
        ));
        assert!(matches!(
            action.generic_value(2).map(OwnedClientTypedValue::semantic),
            Some(ClientTypedValueSemantic::Text(b"label"))
        ));
        assert!(matches!(
            action.generic_value(3).map(OwnedClientTypedValue::semantic),
            Some(ClientTypedValueSemantic::Reference(_))
        ));
        assert!(matches!(
            action.generic_value(4).map(OwnedClientTypedValue::semantic),
            Some(ClientTypedValueSemantic::AlternateText(b"alternate"))
        ));
        assert!(action.generic_value(5).is_none());
    }

    #[test]
    fn session_actions_resolve_only_live_client_cid_namespaces() {
        use crate::typed_value::{ClientCidNamespaceState, ClientCidTarget};

        let reference = |kind, index| OwnedClientTypedValue::TaggedThree {
            first: kind,
            second: index,
            trailing: b"target".to_vec(),
        };
        let mut namespaces = ClientCidNamespaceState::default();
        namespaces.assign_table_a(5);
        namespaces.replace_table_b([(8, 21)]);

        let verb = SessionAction::InvokeVerb {
            verb_index: 1,
            arguments: vec![reference(1, 5)],
        };
        assert_eq!(
            verb.resolve_client_cid(0, &namespaces),
            Some(ClientCidTarget::TableA { index: 5 })
        );
        let prompt = SessionAction::PromptReply {
            prompt_id: 2,
            value: reference(2, 8),
        };
        assert_eq!(
            prompt.resolve_client_cid(0, &namespaces),
            Some(ClientCidTarget::TableB {
                index: 8,
                generation: 21,
            })
        );
        let mouse = SessionAction::Mouse {
            command_reference: 3,
            operation: crate::input::MouseOperation::Drag,
            target_reference_kind: 1,
            target_reference_payload: 5,
            values: vec![
                OwnedClientTypedValue::NumberBits(1.0f32.to_bits()),
                OwnedClientTypedValue::NumberBits(2.0f32.to_bits()),
                reference(1, 5),
                OwnedClientTypedValue::Text(Vec::new()),
                OwnedClientTypedValue::Text(Vec::new()),
            ],
        };
        assert_eq!(mouse.resolve_client_cid(0, &namespaces), None);
        assert_eq!(
            mouse.resolve_client_cid(2, &namespaces),
            Some(ClientCidTarget::TableA { index: 5 })
        );
        assert_eq!(
            mouse.resolve_mouse_source(&namespaces),
            Some(ClientCidTarget::TableA { index: 5 })
        );
        assert_eq!(
            mouse.resolve_mouse_target(&namespaces),
            Some(ClientCidTarget::TableA { index: 5 })
        );

        namespaces.replace_table_b([(8, 22)]);
        assert_eq!(
            prompt.resolve_client_cid(0, &namespaces),
            Some(ClientCidTarget::TableB {
                index: 8,
                generation: 22,
            })
        );
        namespaces.replace_table_b([]);
        assert_eq!(prompt.resolve_client_cid(0, &namespaces), None);
    }

    fn initialize(state: &mut ConnectionState, sequence: &mut u16) {
        send(
            state,
            sequence,
            CLIENT_PHASE_ONE_TYPE,
            &canonical_phase_one(),
        )
        .unwrap();
        send(state, sequence, CLIENT_PHASE_TWO_ACK_TYPE, &[]).unwrap();
        send(state, sequence, CLIENT_INPUT_STATE_TYPE, &[0; 2]).unwrap();
        send(state, sequence, CLIENT_VIEW_READY_TYPE, &[0; 4]).unwrap();
        // Repeated and reordered readiness signals are deliberately tolerated.
        send(state, sequence, CLIENT_VIEW_READY_TYPE, &[0; 4]).unwrap();
        send(state, sequence, CLIENT_INITIALIZATION_ACK_TYPE, &[]).unwrap();
    }

    #[test]
    fn initialization_is_tolerant_but_phase_safe() {
        let mut sequence = 0x83ce;
        let mut state = ConnectionState::new(sequence, 2);
        initialize(&mut state, &mut sequence);
        assert_eq!(state.phase(), SessionPhase::AwaitResourceRegistration);
        assert_eq!(
            state.initialization(),
            InitializationProgress {
                view_ready: true,
                input_state: true,
                acknowledged: true,
            }
        );
        let action = send(
            &mut state,
            &mut sequence,
            CLIENT_RESOURCE_REGISTRATION_TYPE,
            &encode_client_resource_registration_payload(1),
        )
        .unwrap();
        assert_eq!(
            action,
            SessionAction::CompleteInitialization {
                registration: Some(1)
            }
        );
        assert_eq!(state.phase(), SessionPhase::Active);
    }

    #[test]
    fn resource_free_initialization_transitions_on_client_control() {
        let mut sequence = 0x83ce;
        let mut state = ConnectionState::new(sequence, 0);
        initialize(&mut state, &mut sequence);
        let action = send(&mut state, &mut sequence, 0x000c, &[]).unwrap();
        assert_eq!(
            action,
            SessionAction::CompleteInitialization { registration: None }
        );
        assert_eq!(state.phase(), SessionPhase::Active);
    }

    #[test]
    fn active_session_accepts_client_mob_view_ready_acknowledgement() {
        let mut sequence = 0x1234;
        let mut state = ConnectionState::new(sequence, 0);
        initialize(&mut state, &mut sequence);
        send(&mut state, &mut sequence, 0x000c, &[]).unwrap();
        let payload = 21_u32.to_le_bytes();
        assert_eq!(
            send(&mut state, &mut sequence, CLIENT_VIEW_READY_TYPE, &payload).unwrap(),
            SessionAction::ActiveControl {
                kind: CLIENT_VIEW_READY_TYPE,
                payload: payload.to_vec(),
            }
        );
        assert_eq!(state.latest_view_ready(), Some(payload.as_slice()));
    }

    #[test]
    fn active_session_accepts_embedded_browser_control_report() {
        let mut sequence = 0x1234;
        let mut state = ConnectionState::new(sequence, 0);
        initialize(&mut state, &mut sequence);
        send(&mut state, &mut sequence, 0x000c, &[]).unwrap();
        let payload = b"lobby_browser\0\0\0\0\0\0\x01";
        assert_eq!(
            send(&mut state, &mut sequence, 0x00a9, payload).unwrap(),
            SessionAction::ActiveControl {
                kind: 0x00a9,
                payload: payload.to_vec(),
            }
        );
        assert_eq!(state.phase(), SessionPhase::Active);
    }

    #[test]
    fn active_session_accepts_offline_typed_mouse_packet() {
        use crate::{
            codec::{WireEncode, WireWriter},
            input::{MouseCommandValues, MouseOperation},
        };

        let mut sequence = 0x1234;
        let mut state = ConnectionState::new(sequence, 2);
        initialize(&mut state, &mut sequence);
        send(
            &mut state,
            &mut sequence,
            CLIENT_RESOURCE_REGISTRATION_TYPE,
            &encode_client_resource_registration_payload(0),
        )
        .unwrap();

        let values = [
            ClientTypedValue::number(3.0),
            ClientTypedValue::number(5.0),
            ClientTypedValue::number(1.0),
            ClientTypedValue::Text(b"map"),
            ClientTypedValue::Text(b"icon-x=3&icon-y=5"),
        ];
        let mut payload = WireWriter::new();
        MouseCommandValues {
            command_reference: 0x2211,
            operation: MouseOperation::MouseDown,
            target_reference_kind: 6,
            target_reference_payload: 0xd0c0_b0a0,
            values: &values,
        }
        .encode(&mut payload)
        .unwrap();

        assert_eq!(
            send(
                &mut state,
                &mut sequence,
                CLIENT_INVOKE_VERB_TYPE,
                payload.as_slice(),
            )
            .unwrap(),
            SessionAction::Mouse {
                command_reference: 0x2211,
                operation: MouseOperation::MouseDown,
                target_reference_kind: 6,
                target_reference_payload: 0xd0c0_b0a0,
                values: values
                    .into_iter()
                    .map(OwnedClientTypedValue::from)
                    .collect(),
            }
        );
    }

    #[test]
    fn active_session_routes_stat_panel_selection_semantically() {
        let mut sequence = 0x2345;
        let mut state = ConnectionState::new(sequence, 2);
        initialize(&mut state, &mut sequence);
        send(
            &mut state,
            &mut sequence,
            CLIENT_RESOURCE_REGISTRATION_TYPE,
            &encode_client_resource_registration_payload(0),
        )
        .unwrap();

        assert_eq!(
            send(
                &mut state,
                &mut sequence,
                CLIENT_STAT_PANEL_SELECTION_TYPE,
                b"\x02\x00\x07Debug\0",
            )
            .unwrap(),
            SessionAction::StatPanelSelection {
                panel_index: 2,
                generation: 7,
                panel_name: b"Debug".to_vec(),
            }
        );
    }

    #[test]
    fn sequence_errors_do_not_advance() {
        let mut state = ConnectionState::new(7, 1);
        assert!(matches!(
            state.accept_packet(InboundPacket {
                sequence: 8,
                kind: CLIENT_PHASE_ONE_TYPE,
                payload: &[],
            }),
            Err(SessionError::WrongSequence {
                expected: 7,
                received: 8
            })
        ));
        assert_eq!(state.expected_sequence(), 7);
    }

    #[test]
    fn active_resource_selection_is_checked_and_retained() {
        let mut sequence = 1;
        let mut state = ConnectionState::new(sequence, 2);
        initialize(&mut state, &mut sequence);
        send(
            &mut state,
            &mut sequence,
            CLIENT_RESOURCE_REGISTRATION_TYPE,
            &encode_client_resource_registration_payload(0),
        )
        .unwrap();
        let action = send(
            &mut state,
            &mut sequence,
            CLIENT_RESOURCE_REGISTRATION_TYPE,
            &encode_client_resource_registration_payload(1),
        )
        .unwrap();
        assert_eq!(action, SessionAction::SelectResource { registration: 1 });
        assert_eq!(state.selected_resource(), Some(1));

        let error = send(
            &mut state,
            &mut sequence,
            CLIENT_RESOURCE_REGISTRATION_TYPE,
            &encode_client_resource_registration_payload(2),
        )
        .unwrap_err();
        assert_eq!(
            error,
            SessionError::ResourceRegistrationOutOfRange {
                registration: 2,
                count: 2,
            }
        );
        assert_eq!(state.selected_resource(), Some(1));
        // Several in one `0x003c` (the FluffStation login under DreamDaemon): every one in range, the first selected.
        let several: Vec<u8> = [1_u32, 0].iter().flat_map(|r| r.to_le_bytes()).collect();
        let action = send(&mut state, &mut sequence, CLIENT_RESOURCE_REGISTRATION_TYPE, &several).unwrap();
        assert_eq!(action, SessionAction::SelectResources { registrations: vec![1, 0] });
        assert_eq!(state.selected_resource(), Some(1));
        let out_of_range: Vec<u8> = [0_u32, 2].iter().flat_map(|r| r.to_le_bytes()).collect();
        assert!(send(&mut state, &mut sequence, CLIENT_RESOURCE_REGISTRATION_TYPE, &out_of_range).is_err());
    }

    #[test]
    fn output_file_transfers_need_no_selection() {
        // DreamDaemon's probe capture (`interface_probe.dm`): `output('interface_probe_spy.html', "probe_spy")`, then the
        // client pulls part 1 by the file's id (13 bytes) or, when cached, completes it (9 bytes), with no `0x003c` before.
        let mut sequence = 1;
        let mut state = ConnectionState::new(sequence, 0);
        initialize(&mut state, &mut sequence);
        assert_eq!(
            send(&mut state, &mut sequence, 0x000c, &[0; 4]).unwrap(),
            SessionAction::CompleteInitialization { registration: None }
        );
        let id = 0x0fbc_a39e_u32;
        let request = [id.to_le_bytes().as_slice(), &[0xff; 4], &[0, 1, 0, 0, 0]].concat();
        let complete = [id.to_le_bytes().as_slice(), &[0xff; 4], &[1]].concat();
        // Not announced: a request before any selection is refused as before.
        assert_eq!(
            send(&mut state, &mut sequence, RESOURCE_EXCHANGE_TYPE, &request).unwrap_err(),
            SessionError::ResourceRequestBeforeSelection
        );
        state.expect_output_file(id);
        let SessionAction::RequestOutputFile { request: pulled } =
            send(&mut state, &mut sequence, RESOURCE_EXCHANGE_TYPE, &request).unwrap()
        else {
            panic!("not an output(file) request")
        };
        assert_eq!((pulled.resource_id, pulled.part_index), (id, 1));
        assert_eq!(
            send(&mut state, &mut sequence, RESOURCE_EXCHANGE_TYPE, &complete).unwrap(),
            SessionAction::OutputFileComplete { resource_id: id }
        );
        // Completed: the id is no longer an output(file) transfer.
        assert!(send(&mut state, &mut sequence, RESOURCE_EXCHANGE_TYPE, &complete).is_err());
    }

    #[test]
    fn active_unknown_packets_follow_target_silent_reset_class() {
        let mut sequence = 1;
        let mut state = ConnectionState::new(sequence, 1);
        initialize(&mut state, &mut sequence);
        send(
            &mut state,
            &mut sequence,
            CLIENT_RESOURCE_REGISTRATION_TYPE,
            &encode_client_resource_registration_payload(0),
        )
        .unwrap();
        assert_eq!(
            send(&mut state, &mut sequence, 0xbeef, &[1, 2]).unwrap_err(),
            SessionError::UnexpectedPacket {
                phase: SessionPhase::Active,
                kind: 0xbeef,
            }
        );
    }

    #[test]
    fn active_capture_backed_inputs_become_owned_actions() {
        let mut sequence = 1;
        let mut state = ConnectionState::new(sequence, 1);
        initialize(&mut state, &mut sequence);
        send(
            &mut state,
            &mut sequence,
            CLIENT_RESOURCE_REGISTRATION_TYPE,
            &encode_client_resource_registration_payload(0),
        )
        .unwrap();

        assert_eq!(
            send(
                &mut state,
                &mut sequence,
                CLIENT_INVOKE_VERB_TYPE,
                &[0, 0, 4, 0, 0, 0xff, 0xff, 0, 0, 0],
            )
            .unwrap(),
            SessionAction::Movement {
                direction: crate::input::MovementDirection::from_raw(4),
            }
        );
        assert_eq!(
            send(
                &mut state,
                &mut sequence,
                CLIENT_PROMPT_REPLY_TYPE,
                b"\x02testing!\0\0\0\0\0",
            )
            .unwrap(),
            SessionAction::PromptReply {
                prompt_id: 0,
                value: OwnedClientTypedValue::Text(b"testing!".to_vec()),
            }
        );
        assert_eq!(
            send(
                &mut state,
                &mut sequence,
                CLIENT_ALERT_REPLY_TYPE,
                b"\0\0\0\0One\0",
            )
            .unwrap(),
            SessionAction::AlertReply {
                prompt_id: 0,
                button: b"One".to_vec(),
            }
        );
    }

    #[test]
    fn initialization_signal_payloads_are_observationally_tolerant() {
        let mut sequence = 9;
        let mut state = ConnectionState::new(sequence, 1);
        send(
            &mut state,
            &mut sequence,
            CLIENT_PHASE_ONE_TYPE,
            &canonical_phase_one(),
        )
        .unwrap();
        assert_eq!(
            send(
                &mut state,
                &mut sequence,
                CLIENT_PHASE_TWO_ACK_TYPE,
                &[0xa5; 256],
            )
            .unwrap(),
            SessionAction::ClientPhaseTwoAcknowledged {
                payload: AcknowledgementPayload::IgnoredExtension(vec![0xa5; 256])
            }
        );
        assert_eq!(
            send(&mut state, &mut sequence, CLIENT_VIEW_READY_TYPE, &[]).unwrap(),
            SessionAction::InitializationSignal(InitializationSignal::ViewReady {
                payload: vec![],
                typed: None,
            })
        );
        assert_eq!(
            send(&mut state, &mut sequence, CLIENT_INPUT_STATE_TYPE, &[1]).unwrap(),
            SessionAction::InitializationSignal(InitializationSignal::InputState {
                payload: vec![1],
                typed: None,
            })
        );
        assert_eq!(state.latest_view_ready(), Some(&b""[..]));
        assert_eq!(state.latest_input_state(), Some(&b"\x01"[..]));
        assert_eq!(state.latest_view_ready_profile(), None);
        assert_eq!(state.latest_input_profile(), None);

        // Exact-width noncanonical profiles are retained and typed, but their
        // contents do not alter readiness or the phase transition rule.
        send(
            &mut state,
            &mut sequence,
            CLIENT_VIEW_READY_TYPE,
            &[1, 2, 3, 4],
        )
        .unwrap();
        send(
            &mut state,
            &mut sequence,
            CLIENT_INPUT_STATE_TYPE,
            &[0x80, 0x55],
        )
        .unwrap();
        assert_eq!(
            state.latest_view_ready_profile().unwrap().kind(),
            crate::input::ViewReadyKind::Unknown([1, 2, 3, 4])
        );
        assert_eq!(
            state.latest_input_profile().unwrap().kind(),
            crate::input::InputStateKind::Unknown([0x80, 0x55])
        );
        assert_eq!(
            state.initialization(),
            InitializationProgress {
                view_ready: true,
                input_state: true,
                acknowledged: false,
            }
        );
        assert_eq!(
            send(
                &mut state,
                &mut sequence,
                CLIENT_INITIALIZATION_ACK_TYPE,
                &[0xff],
            )
            .unwrap(),
            SessionAction::InitializationSignal(InitializationSignal::InitializationAcknowledged {
                payload: AcknowledgementPayload::IgnoredExtension(vec![0xff])
            })
        );
        assert_eq!(state.phase(), SessionPhase::AwaitResourceRegistration);
    }
}
