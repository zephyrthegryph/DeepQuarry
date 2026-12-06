//! Conformance records for comparing controlled DreamDaemon observations with
//! RustyDream. This crate intentionally stores semantic observations rather
//! than proprietary program or resource data.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

use rustydream_protocol::{
    packet::{ClientPacket, ServerDecodeContext, ServerPacket, StatefulServerDecoder},
    transport::{
        DEFAULT_MAX_FRAME_LEN, RunsubState, add_server_key_contribution,
        decode_encrypted_client_frame, decode_encrypted_client_phase_one,
        decode_encrypted_server_frame, decode_interactive_client_handshake,
        decode_interactive_server_handshake_plaintext, decode_large_server_frame,
        recover_interactive_key,
    },
    world::{
        DEFAULT_MAX_WORLD_CELLS, MAP_INITIALIZATION_TYPE, VIEW_BOUNDS_TYPE, WorldStreamState,
        decode_map_window_prefix, decode_view_bounds,
    },
};

pub const CORPUS_FORMAT_VERSION: u32 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FieldGapImpact {
    ImplementationImpact,
    EvidenceOnly,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProtocolFieldGap {
    pub id: String,
    pub direction: String,
    pub selector: Option<u16>,
    pub status: String,
    pub impact: FieldGapImpact,
    pub current_handling: String,
    pub evidence_needed: String,
    pub blocks_full_support: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProtocolFieldGapInventory {
    pub target: String,
    pub scope: String,
    pub gaps: Vec<ProtocolFieldGap>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProtocolFieldGapSummary {
    pub total: usize,
    pub implementation_impact_count: usize,
    pub evidence_only_count: usize,
    pub implementation_impact_ids: Vec<String>,
    pub evidence_only_ids: Vec<String>,
}

pub fn protocol_field_gap_inventory_516_1687() -> ProtocolFieldGapInventory {
    serde_json::from_str(include_str!(
        "../../../docs/protocol-field-gaps-516.1687.json"
    ))
    .expect("checked-in protocol field-gap inventory must remain valid")
}

pub fn protocol_field_gap_summary_516_1687() -> ProtocolFieldGapSummary {
    let inventory = protocol_field_gap_inventory_516_1687();
    let implementation_impact_ids = inventory
        .gaps
        .iter()
        .filter(|gap| gap.impact == FieldGapImpact::ImplementationImpact)
        .map(|gap| gap.id.clone())
        .collect::<Vec<_>>();
    let evidence_only_ids = inventory
        .gaps
        .iter()
        .filter(|gap| gap.impact == FieldGapImpact::EvidenceOnly)
        .map(|gap| gap.id.clone())
        .collect::<Vec<_>>();
    ProtocolFieldGapSummary {
        total: inventory.gaps.len(),
        implementation_impact_count: implementation_impact_ids.len(),
        evidence_only_count: evidence_only_ids.len(),
        implementation_impact_ids,
        evidence_only_ids,
    }
}

/// Metadata required to reproduce a wire observation. Authentication material
/// and other secrets must be removed before constructing this record.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CaptureManifest {
    pub format_version: u32,
    pub probe: String,
    pub client_version: String,
    pub server_version: String,
    pub cache_state: String,
    pub upstream: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TransportChunk {
    pub sequence: u64,
    pub unix_time_ns: u128,
    pub direction: Direction,
    pub bytes_hex: String,
}

impl TransportChunk {
    pub fn bytes(&self) -> Result<Vec<u8>, hex::FromHexError> {
        hex::decode(&self.bytes_hex)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Capture {
    pub manifest: CaptureManifest,
    pub chunks: Vec<TransportChunk>,
}

impl Capture {
    pub fn normalize(&mut self) {
        self.chunks.sort_by_key(|chunk| chunk.sequence);
    }

    pub fn validate(&self) -> Result<(), CaptureError> {
        if self.manifest.format_version != CORPUS_FORMAT_VERSION {
            return Err(CaptureError::UnsupportedVersion(
                self.manifest.format_version,
            ));
        }
        for pair in self.chunks.windows(2) {
            if pair[0].sequence >= pair[1].sequence {
                return Err(CaptureError::NonMonotonicSequence);
            }
        }
        for chunk in &self.chunks {
            chunk.bytes().map_err(CaptureError::InvalidHex)?;
        }
        Ok(())
    }

    pub fn directional_bytes(&self, direction: Direction) -> Result<Vec<u8>, CaptureError> {
        let mut bytes = Vec::new();
        for chunk in &self.chunks {
            if chunk.direction == direction {
                bytes.extend(chunk.bytes().map_err(CaptureError::InvalidHex)?);
            }
        }
        Ok(bytes)
    }

    /// Decrypt and dispatch a complete BYOND 516.1687 interactive session.
    ///
    /// This is the canonical offline conformance entry point. It deliberately
    /// uses only captured bytes and the public protocol API, so corpus audits
    /// cannot accidentally depend on a running BYOND installation.
    pub fn replay_516_1687(&self) -> Result<ReplayReport, ReplayError> {
        self.validate().map_err(ReplayError::capture)?;
        let client = self
            .directional_bytes(Direction::ClientToServer)
            .map_err(ReplayError::capture)?;
        let server = self
            .directional_bytes(Direction::ServerToClient)
            .map_err(ReplayError::capture)?;

        let (hello, client_tail) = decode_interactive_client_handshake(&client)
            .map_err(|error| ReplayError::protocol("client handshake", error))?;
        let initial_key = recover_interactive_key(
            hello.encryption_key_modified,
            hello.minimum_version,
            hello.byond_version,
        );
        if server.len() < 4 {
            return Err(ReplayError::Malformed(
                "server handshake header is truncated",
            ));
        }
        let server_hello_len = u16::from_be_bytes([server[2], server[3]]) as usize;
        if server.len() < 4 + server_hello_len {
            return Err(ReplayError::Malformed(
                "server handshake payload is truncated",
            ));
        }
        let mut cipher = RunsubState::new(initial_key, 0);
        let server_plain = cipher
            .decrypt_message(&server[4..4 + server_hello_len])
            .map_err(|error| ReplayError::protocol("server handshake decryption", error))?;
        let server_hello = decode_interactive_server_handshake_plaintext(&server_plain)
            .map_err(|error| ReplayError::protocol("server handshake", error))?;
        let session_key = add_server_key_contribution(initial_key, server_hello.key_contribution);

        let client_hello_len = u16::from_be_bytes([client[2], client[3]]) as usize;
        let mut frames = vec![
            ReplayFrame::handshake(Direction::ClientToServer, client_hello_len),
            ReplayFrame::handshake(Direction::ServerToClient, server_hello_len),
        ];
        let (sequence, phase_one, mut tail) =
            decode_encrypted_client_phase_one(client_tail, session_key, DEFAULT_MAX_FRAME_LEN)
                .map_err(|error| ReplayError::protocol("client phase one", error))?;
        let packet = ClientPacket::decode(0x001a, &phase_one)
            .map_err(|error| ReplayError::protocol("client phase-one dispatch", error))?;
        frames.push(ReplayFrame::client(
            sequence,
            0x001a,
            phase_one.len(),
            &packet,
        ));
        while !tail.is_empty() {
            let (sequence, packet_type, payload, rest) =
                decode_encrypted_client_frame(tail, session_key, DEFAULT_MAX_FRAME_LEN)
                    .map_err(|error| ReplayError::protocol("client frame", error))?;
            let packet = ClientPacket::decode(packet_type, &payload)
                .map_err(|error| ReplayError::protocol("client packet dispatch", error))?;
            frames.push(ReplayFrame::client(
                sequence,
                packet_type,
                payload.len(),
                &packet,
            ));
            tail = rest;
        }

        let server_frame_start = frames.len();
        let mut server_payloads = Vec::new();
        let mut tail = &server[4 + server_hello_len..];
        while !tail.is_empty() {
            let outer_packet_type =
                (tail.len() >= 2).then(|| u16::from_be_bytes([tail[0], tail[1]]));
            let is_extended = outer_packet_type == Some(0x00a0);
            let (packet_type, payload, rest) = if is_extended {
                decode_large_server_frame(
                    tail,
                    session_key,
                    rustydream_protocol::resources::DEFAULT_MAX_RESOURCE_TRANSFER_LEN,
                )
                .map_err(|error| ReplayError::protocol("extended server frame", error))?
            } else {
                decode_encrypted_server_frame(tail, session_key, DEFAULT_MAX_FRAME_LEN)
                    .map_err(|error| ReplayError::protocol("server frame", error))?
            };
            let packet = ServerPacket::decode(packet_type, &payload)
                .map_err(|error| ReplayError::protocol("server packet dispatch", error))?;
            frames.push(ReplayFrame::server(
                packet_type,
                payload.len(),
                is_extended.then_some(0x00a0),
                &packet,
            ));
            server_payloads.push((packet_type, payload));
            tail = rest;
        }

        let stateful_world_dimensions = infer_world_dimensions(&server_payloads)?;
        let mut stateful_context_frames = 0;
        let mut stateful_semantic_frames = 0;
        let mut stateful_rejected_frames = 0;
        if let Some(dimensions) = stateful_world_dimensions {
            let world =
                WorldStreamState::new(dimensions, DEFAULT_MAX_WORLD_CELLS).map_err(|error| {
                    ReplayError::protocol("world-state initialization", format!("{error:?}"))
                })?;
            let mut decoder = StatefulServerDecoder::new(world, ServerDecodeContext::default());
            for (offset, (packet_type, payload)) in server_payloads.iter().enumerate() {
                if matches!(*packet_type, 0x0008 | 0x0020) {
                    stateful_context_frames += 1;
                    match decoder.decode(*packet_type, payload) {
                        Ok(_) => {
                            stateful_semantic_frames += 1;
                            frames[server_frame_start + offset].stateful_dispatch =
                                Some(StatefulDispatchCoverage::Typed);
                        }
                        Err(error) => {
                            stateful_rejected_frames += 1;
                            frames[server_frame_start + offset].stateful_dispatch =
                                Some(StatefulDispatchCoverage::Rejected);
                            frames[server_frame_start + offset].stateful_error =
                                Some(format!("{error:?}"));
                        }
                    }
                } else {
                    decoder.decode(*packet_type, payload).map_err(|error| {
                        ReplayError::protocol(
                            "stateful server packet dispatch",
                            format!("type=0x{packet_type:04x}: {error:?}"),
                        )
                    })?;
                }
            }
        }

        Ok(ReplayReport {
            probe: self.manifest.probe.clone(),
            client_version: hello.byond_version,
            client_minor_version: hello.byond_minor_version,
            server_version: server_hello.byond_version,
            stateful_world_dimensions,
            stateful_context_frames,
            stateful_semantic_frames,
            stateful_rejected_frames,
            frames,
        })
    }
}

fn infer_world_dimensions(
    server_payloads: &[(u16, Vec<u8>)],
) -> Result<Option<[u16; 3]>, ReplayError> {
    let mut plane = None;
    let mut z_level = None;
    for (kind, payload) in server_payloads {
        if *kind == VIEW_BOUNDS_TYPE {
            let bounds = decode_view_bounds(payload)
                .map_err(|error| ReplayError::protocol("view dimensions", error))?;
            plane = Some([bounds[0], bounds[1]]);
        } else if *kind == MAP_INITIALIZATION_TYPE && payload.first() == Some(&0xe7) {
            let window = decode_map_window_prefix(payload)
                .map_err(|error| ReplayError::protocol("map dimensions", error))?;
            z_level = Some(window.z_level);
        }
    }
    Ok(plane.map(|[width, height]| [width, height, z_level.unwrap_or(1)]))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DispatchCoverage {
    Typed,
    ContextRequired,
    ExtendedTransport,
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StatefulDispatchCoverage {
    Typed,
    Rejected,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReplayFrame {
    pub direction: Direction,
    pub sequence: Option<u16>,
    pub packet_type: u16,
    pub payload_len: usize,
    pub dispatch: DispatchCoverage,
    /// Outer transport selector when this application packet was carried in
    /// an extended-length envelope. This is independent observation evidence,
    /// not a second application packet.
    pub transport_envelope: Option<u16>,
    /// Independent semantic coverage for packet families intentionally left
    /// context-required by generic dispatch.
    pub stateful_dispatch: Option<StatefulDispatchCoverage>,
    /// Exact stateful rejection reason, retained only when semantic dispatch
    /// rejected the context-dependent payload.
    pub stateful_error: Option<String>,
}

impl ReplayFrame {
    fn handshake(direction: Direction, payload_len: usize) -> Self {
        Self {
            direction,
            sequence: None,
            packet_type: 0x0001,
            payload_len,
            dispatch: DispatchCoverage::Typed,
            transport_envelope: None,
            stateful_dispatch: None,
            stateful_error: None,
        }
    }

    fn client(
        sequence: u16,
        packet_type: u16,
        payload_len: usize,
        packet: &ClientPacket<'_>,
    ) -> Self {
        let dispatch = if matches!(packet, ClientPacket::Unknown(_)) {
            DispatchCoverage::Unknown
        } else {
            DispatchCoverage::Typed
        };
        Self {
            direction: Direction::ClientToServer,
            sequence: Some(sequence),
            packet_type,
            payload_len,
            dispatch,
            transport_envelope: None,
            stateful_dispatch: None,
            stateful_error: None,
        }
    }

    fn server(
        packet_type: u16,
        payload_len: usize,
        transport_envelope: Option<u16>,
        packet: &ServerPacket<'_>,
    ) -> Self {
        let dispatch = match packet {
            ServerPacket::ExtendedTransport(_) => DispatchCoverage::ExtendedTransport,
            ServerPacket::Unknown(_) => DispatchCoverage::Unknown,
            _ => DispatchCoverage::Typed,
        };
        Self {
            direction: Direction::ServerToClient,
            sequence: None,
            packet_type,
            payload_len,
            dispatch,
            transport_envelope,
            stateful_dispatch: None,
            stateful_error: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReplayReport {
    pub probe: String,
    pub client_version: u32,
    pub client_minor_version: u32,
    pub server_version: u32,
    pub stateful_world_dimensions: Option<[u16; 3]>,
    pub stateful_context_frames: usize,
    pub stateful_semantic_frames: usize,
    pub stateful_rejected_frames: usize,
    pub frames: Vec<ReplayFrame>,
}

impl ReplayReport {
    pub fn packet_counts(&self) -> BTreeMap<(Direction, u16), usize> {
        let mut counts = BTreeMap::new();
        for frame in &self.frames {
            *counts
                .entry((frame.direction, frame.packet_type))
                .or_default() += 1;
            if let Some(envelope) = frame.transport_envelope {
                *counts.entry((frame.direction, envelope)).or_default() += 1;
            }
        }
        counts
    }

    pub fn unresolved_frames(&self) -> impl Iterator<Item = &ReplayFrame> {
        self.frames
            .iter()
            .filter(|frame| frame.dispatch != DispatchCoverage::Typed)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TargetSelectorGap {
    pub direction: Direction,
    pub packet_type: u16,
    pub name: String,
    pub inventory_coverage: String,
}

/// Corpus evidence is separate from decoder success: a corpus can have zero
/// unresolved frames while observing only a subset of the target inventory.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TargetSelectorCoverage {
    pub target_selector_count: usize,
    pub observed_target_selector_count: usize,
    pub unobserved_target_selectors: Vec<TargetSelectorGap>,
    pub semantic_evidence_gaps: Vec<TargetSelectorGap>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CoverageAxis {
    Covered,
    NotRequired,
    Missing,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GoldenVectorProvenance {
    RetainedCapture,
    RetainedHeadlessCapture,
    StaticClientGenerator,
    DocumentedControlledCapture,
    DocumentedHeadlessDifferential,
    ProtocolGenerated,
    Missing,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SelectorCoverageRow {
    pub direction: Direction,
    pub packet_type: u16,
    pub name: String,
    pub decoder: CoverageAxis,
    pub encoder: CoverageAxis,
    pub state_semantics: CoverageAxis,
    pub golden_vector_provenance: GoldenVectorProvenance,
    pub raw_capture: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SelectorCoverageMatrix {
    pub target_selector_count: usize,
    pub decoder_deficits: usize,
    pub encoder_deficits: usize,
    pub state_semantics_deficits: usize,
    pub golden_vector_deficits: usize,
    pub raw_capture_deficits: usize,
    pub selectors: Vec<SelectorCoverageRow>,
}

/// Build the executable evidence matrix. API coverage comes from the pinned
/// inventory; raw evidence comes from authoritative replay reports or the
/// separately retained sanitized headless observations. Constructed-vector
/// provenance is explicit and does not imply raw capture.
pub fn selector_coverage_matrix(reports: &[ReplayReport]) -> SelectorCoverageMatrix {
    use rustydream_protocol::inventory::{
        Direction as InventoryDirection, OUTER_SELECTOR_INVENTORY_516_1687,
    };
    let observed: BTreeSet<_> = reports
        .iter()
        .flat_map(|report| report.packet_counts().into_keys())
        .collect();
    // Implemented by ConnectionState (phase/resource ordering) or a
    // ConnectionProtocolState correlation tracker.
    let stateful_client = [
        0x0000, 0x000b, 0x000d, 0x0019, 0x001a, 0x003c, 0x0062, 0x006b, 0x0092, 0x009f, 0x00b7,
    ];
    let stateful_server = [
        0x0007, 0x0008, 0x0009, 0x000e, 0x0018, 0x0020, 0x0026, 0x0027, 0x0033, 0x0034, 0x0037,
        0x0038, 0x003b, 0x003e, 0x0061, 0x0062, 0x006a, 0x006d, 0x0071, 0x0076, 0x0084, 0x008d,
        0x0092, 0x009f, 0x00a0, 0x00a7, 0x00a8, 0x00c8, 0x00cd, 0x00ef, 0x00f0, 0x00fe,
    ];
    let mut selectors = Vec::with_capacity(OUTER_SELECTOR_INVENTORY_516_1687.len());
    for entry in OUTER_SELECTOR_INVENTORY_516_1687 {
        let direction = match entry.direction {
            InventoryDirection::ClientToServer => Direction::ClientToServer,
            InventoryDirection::ServerToClient => Direction::ServerToClient,
        };
        let retained_headless = direction == Direction::ServerToClient
            && matches!(
                entry.selector,
                0x0033 | 0x0034 | 0x006d | 0x00a0 | 0x00a7 | 0x00a8 | 0x00f0
            );
        let raw_capture = observed.contains(&(direction, entry.selector)) || retained_headless;
        let golden_vector_provenance = if raw_capture {
            if retained_headless {
                GoldenVectorProvenance::RetainedHeadlessCapture
            } else {
                GoldenVectorProvenance::RetainedCapture
            }
        } else {
            match (direction, entry.selector) {
                (Direction::ClientToServer, 0x006b) => {
                    GoldenVectorProvenance::StaticClientGenerator
                }
                (Direction::ClientToServer, 0x0081) => {
                    GoldenVectorProvenance::DocumentedHeadlessDifferential
                }
                (Direction::ServerToClient, 0x0033 | 0x0034) => {
                    GoldenVectorProvenance::DocumentedControlledCapture
                }
                _ => GoldenVectorProvenance::Missing,
            }
        };
        let state_required = match direction {
            Direction::ClientToServer => stateful_client.contains(&entry.selector),
            Direction::ServerToClient => stateful_server.contains(&entry.selector),
        };
        selectors.push(SelectorCoverageRow {
            direction,
            packet_type: entry.selector,
            name: entry.name.to_owned(),
            decoder: CoverageAxis::Covered,
            encoder: if direction == Direction::ServerToClient {
                CoverageAxis::Covered
            } else {
                CoverageAxis::NotRequired
            },
            state_semantics: if state_required {
                CoverageAxis::Covered
            } else {
                CoverageAxis::NotRequired
            },
            golden_vector_provenance,
            raw_capture,
        });
    }
    SelectorCoverageMatrix {
        target_selector_count: selectors.len(),
        decoder_deficits: selectors
            .iter()
            .filter(|row| row.decoder == CoverageAxis::Missing)
            .count(),
        encoder_deficits: selectors
            .iter()
            .filter(|row| row.encoder == CoverageAxis::Missing)
            .count(),
        state_semantics_deficits: selectors
            .iter()
            .filter(|row| row.state_semantics == CoverageAxis::Missing)
            .count(),
        golden_vector_deficits: selectors
            .iter()
            .filter(|row| row.golden_vector_provenance == GoldenVectorProvenance::Missing)
            .count(),
        raw_capture_deficits: selectors.iter().filter(|row| !row.raw_capture).count(),
        selectors,
    }
}

pub fn target_selector_coverage(reports: &[ReplayReport]) -> TargetSelectorCoverage {
    use rustydream_protocol::inventory::{
        Direction as InventoryDirection, GrammarCoverage, OUTER_SELECTOR_INVENTORY_516_1687,
    };
    let observed: BTreeSet<_> = reports
        .iter()
        .flat_map(|report| report.frames.iter())
        .flat_map(|frame| {
            std::iter::once((frame.direction, frame.packet_type)).chain(
                frame
                    .transport_envelope
                    .map(|selector| (frame.direction, selector)),
            )
        })
        .collect();
    let gap = |entry: &rustydream_protocol::inventory::SelectorInventoryEntry| TargetSelectorGap {
        direction: match entry.direction {
            InventoryDirection::ClientToServer => Direction::ClientToServer,
            InventoryDirection::ServerToClient => Direction::ServerToClient,
        },
        packet_type: entry.selector,
        name: entry.name.to_owned(),
        inventory_coverage: format!("{:?}", entry.coverage),
    };
    let is_observed = |entry: &rustydream_protocol::inventory::SelectorInventoryEntry| {
        observed.contains(&(
            match entry.direction {
                InventoryDirection::ClientToServer => Direction::ClientToServer,
                InventoryDirection::ServerToClient => Direction::ServerToClient,
            },
            entry.selector,
        ))
    };
    TargetSelectorCoverage {
        target_selector_count: OUTER_SELECTOR_INVENTORY_516_1687.len(),
        observed_target_selector_count: OUTER_SELECTOR_INVENTORY_516_1687
            .iter()
            .filter(|entry| is_observed(entry))
            .count(),
        unobserved_target_selectors: OUTER_SELECTOR_INVENTORY_516_1687
            .iter()
            .filter(|entry| !is_observed(entry))
            .map(gap)
            .collect(),
        semantic_evidence_gaps: OUTER_SELECTOR_INVENTORY_516_1687
            .iter()
            .filter(|entry| entry.coverage == GrammarCoverage::BoundedOpaque)
            .map(gap)
            .collect(),
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReplayError {
    Capture(String),
    Protocol {
        stage: &'static str,
        message: String,
    },
    Malformed(&'static str),
}

impl ReplayError {
    fn capture(error: impl std::fmt::Display) -> Self {
        Self::Capture(error.to_string())
    }
    fn protocol(stage: &'static str, error: impl std::fmt::Display) -> Self {
        Self::Protocol {
            stage,
            message: error.to_string(),
        }
    }
}

impl std::fmt::Display for ReplayError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Capture(message) => write!(f, "capture validation failed: {message}"),
            Self::Protocol { stage, message } => write!(f, "{stage} failed: {message}"),
            Self::Malformed(message) => f.write_str(message),
        }
    }
}

impl std::error::Error for ReplayError {}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WireEnvelope {
    pub offset: usize,
    pub sequence: Option<u16>,
    pub packet_type: u16,
    pub payload_hex: String,
}

/// Split a directional 516.1687 byte stream into its plaintext envelopes.
/// Payload bytes may still be encrypted. Client streams begin with one
/// sequence-free handshake; every later client envelope has a BE sequence.
pub fn split_516_stream(
    direction: Direction,
    bytes: &[u8],
) -> Result<Vec<WireEnvelope>, StreamError> {
    let mut frames = Vec::new();
    let mut offset = 0;
    let mut first_client_frame = direction == Direction::ClientToServer;
    while offset < bytes.len() {
        let has_sequence = direction == Direction::ClientToServer && !first_client_frame;
        let header_len = if has_sequence { 6 } else { 4 };
        if bytes.len() - offset < header_len {
            return Err(StreamError::TrailingBytes {
                offset,
                count: bytes.len() - offset,
            });
        }
        let sequence = has_sequence.then(|| u16::from_be_bytes([bytes[offset], bytes[offset + 1]]));
        let type_offset = offset + usize::from(has_sequence) * 2;
        let packet_type = u16::from_be_bytes([bytes[type_offset], bytes[type_offset + 1]]);
        let payload_len =
            u16::from_be_bytes([bytes[type_offset + 2], bytes[type_offset + 3]]) as usize;
        let frame_len = header_len
            .checked_add(payload_len)
            .ok_or(StreamError::InvalidLength { offset })?;
        if bytes.len() - offset < frame_len {
            return Err(StreamError::IncompleteFrame {
                offset,
                declared: payload_len,
                available: bytes.len() - offset - header_len,
            });
        }
        let payload_start = offset + header_len;
        frames.push(WireEnvelope {
            offset,
            sequence,
            packet_type,
            payload_hex: hex::encode(&bytes[payload_start..payload_start + payload_len]),
        });
        offset += frame_len;
        first_client_frame = false;
    }
    Ok(frames)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StreamError {
    TrailingBytes {
        offset: usize,
        count: usize,
    },
    InvalidLength {
        offset: usize,
    },
    IncompleteFrame {
        offset: usize,
        declared: usize,
        available: usize,
    },
}

impl std::fmt::Display for StreamError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "wire stream error: {self:?}")
    }
}

impl std::error::Error for StreamError {}

#[derive(Debug)]
pub enum CaptureError {
    UnsupportedVersion(u32),
    NonMonotonicSequence,
    InvalidHex(hex::FromHexError),
}

impl std::fmt::Display for CaptureError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::UnsupportedVersion(version) => write!(f, "unsupported capture version {version}"),
            Self::NonMonotonicSequence => f.write_str("capture sequences are not increasing"),
            Self::InvalidHex(error) => write!(f, "invalid capture hex: {error}"),
        }
    }
}

impl std::error::Error for CaptureError {}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Observation {
    pub probe: String,
    pub sequence: u64,
    pub event: Event,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "data", rename_all = "snake_case")]
pub enum Event {
    Connected,
    Disconnected,
    Text(String),
    Command(String),
    ProtocolFrame {
        direction: Direction,
        bytes_hex: String,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Direction {
    ClientToServer,
    ServerToClient,
}

pub fn compare(expected: &[Observation], actual: &[Observation]) -> Result<(), Mismatch> {
    if expected == actual {
        Ok(())
    } else {
        let first_difference = expected
            .iter()
            .zip(actual)
            .position(|(left, right)| left != right)
            .unwrap_or_else(|| expected.len().min(actual.len()));
        Err(Mismatch {
            first_difference,
            expected_len: expected.len(),
            actual_len: actual.len(),
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mismatch {
    pub first_difference: usize,
    pub expected_len: usize,
    pub actual_len: usize,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reports_first_difference() {
        let event = |sequence, text: &str| Observation {
            probe: "text".into(),
            sequence,
            event: Event::Text(text.into()),
        };
        let mismatch =
            compare(&[event(0, "a"), event(1, "b")], &[event(0, "a")]).expect_err("length differs");
        assert_eq!(mismatch.first_difference, 1);
    }

    #[test]
    fn capture_validation_rejects_reordered_chunks() {
        let mut capture = Capture {
            manifest: CaptureManifest {
                format_version: CORPUS_FORMAT_VERSION,
                probe: "handshake".into(),
                client_version: "516.1687".into(),
                server_version: "516.1687".into(),
                cache_state: "fresh".into(),
                upstream: "127.0.0.1:1234".into(),
            },
            chunks: vec![
                TransportChunk {
                    sequence: 2,
                    unix_time_ns: 2,
                    direction: Direction::ServerToClient,
                    bytes_hex: "00".into(),
                },
                TransportChunk {
                    sequence: 1,
                    unix_time_ns: 1,
                    direction: Direction::ClientToServer,
                    bytes_hex: "01".into(),
                },
            ],
        };
        assert!(matches!(
            capture.validate(),
            Err(CaptureError::NonMonotonicSequence)
        ));
        capture.normalize();
        capture.validate().unwrap();
    }

    #[test]
    fn splits_client_handshake_and_sequenced_frames() {
        let bytes = hex::decode("000100020102123400020001ff").unwrap();
        let frames = split_516_stream(Direction::ClientToServer, &bytes).unwrap();
        assert_eq!(frames.len(), 2);
        assert_eq!(frames[0].sequence, None);
        assert_eq!(frames[0].packet_type, 1);
        assert_eq!(frames[1].sequence, Some(0x1234));
        assert_eq!(frames[1].packet_type, 2);
        assert_eq!(frames[1].payload_hex, "ff");
    }

    #[test]
    fn extended_transport_envelope_is_observation_evidence_not_a_semantic_gap() {
        let report = ReplayReport {
            probe: "extended".into(),
            client_version: 516,
            client_minor_version: 1687,
            server_version: 516,
            stateful_world_dimensions: None,
            stateful_context_frames: 0,
            stateful_semantic_frames: 0,
            stateful_rejected_frames: 0,
            frames: vec![ReplayFrame {
                direction: Direction::ServerToClient,
                sequence: None,
                packet_type: 0x009f,
                payload_len: 70_000,
                dispatch: DispatchCoverage::Typed,
                transport_envelope: Some(0x00a0),
                stateful_dispatch: None,
                stateful_error: None,
            }],
        };
        assert_eq!(
            report
                .packet_counts()
                .get(&(Direction::ServerToClient, 0x00a0)),
            Some(&1)
        );
        let coverage = target_selector_coverage(&[report]);
        assert!(!coverage.unobserved_target_selectors.iter().any(|gap| {
            gap.direction == Direction::ServerToClient && gap.packet_type == 0x00a0
        }));
        assert!(!coverage.semantic_evidence_gaps.iter().any(|gap| {
            gap.direction == Direction::ServerToClient && gap.packet_type == 0x00a0
        }));
    }
}
