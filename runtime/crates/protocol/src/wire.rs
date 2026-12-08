//! Proven BYOND 516.1687 wire structures and codecs.
//!
//! This implementation module is private. Public consumers use the domain
//! modules exposed by the crate root.

use crate::codec::{WireDecode, WireEncode};
use std::fmt;

/// The packet kind used by the public/unauthed world Topic query protocol.
pub const TOPIC_PACKET_ID: u8 = 0x83;
/// Bytes after the length field and before the topic string in a request.
pub const TOPIC_REQUEST_RESERVED: usize = 5;
/// Conservative default suitable for accepting untrusted network input.
pub const DEFAULT_MAX_FRAME_LEN: usize = 64 * 1024;

/// Type of the initial client-to-server interactive handshake.
pub const INTERACTIVE_HANDSHAKE_TYPE: u16 = 0x0001;
/// Modern client handshake payload size documented by `byond-data-docs`.
pub const MODERN_CLIENT_HANDSHAKE_LEN: usize = 18;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DecodeError {
    Incomplete { needed: usize },
    InvalidPrefix(u8),
    FrameTooLarge { declared: usize, maximum: usize },
    UnexpectedPacketId(u8),
    InvalidTopicRequest,
    InvalidResponse,
    InvalidInteractiveHandshake,
    InvalidInteractiveServerHandshake,
    InvalidEncryptedInteractiveFrame,
    InvalidInitializationPacket,
    RunsubMissingChecksum,
    RunsubChecksumMismatch { expected: u8, actual: u8 },
}

impl fmt::Display for DecodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Incomplete { needed } => {
                write!(f, "incomplete frame; need {needed} more byte(s)")
            }
            Self::InvalidPrefix(value) => write!(f, "invalid BYOND frame prefix {value:#04x}"),
            Self::FrameTooLarge { declared, maximum } => {
                write!(
                    f,
                    "declared frame length {declared} exceeds limit {maximum}"
                )
            }
            Self::UnexpectedPacketId(id) => write!(f, "unexpected packet id {id:#04x}"),
            Self::InvalidTopicRequest => f.write_str("invalid Topic request"),
            Self::InvalidResponse => f.write_str("invalid Topic response"),
            Self::InvalidInteractiveHandshake => {
                f.write_str("invalid interactive client handshake")
            }
            Self::InvalidInteractiveServerHandshake => {
                f.write_str("invalid interactive server handshake")
            }
            Self::InvalidEncryptedInteractiveFrame => {
                f.write_str("invalid encrypted interactive frame")
            }
            Self::InvalidInitializationPacket => f.write_str("invalid initialization packet"),
            Self::RunsubMissingChecksum => f.write_str("RUNSUB message has no checksum byte"),
            Self::RunsubChecksumMismatch { expected, actual } => write!(
                f,
                "RUNSUB checksum mismatch: expected {expected:#04x}, received {actual:#04x}"
            ),
        }
    }
}

/// Recover the initial interactive encryption key from the modified value in
/// the client handshake. Arithmetic is explicitly modulo 2^32.
pub fn recover_interactive_key(
    encryption_key_modified: u32,
    minimum_version: u32,
    byond_version: u32,
) -> u32 {
    encryption_key_modified.wrapping_add(
        minimum_version
            .wrapping_mul(0x1_0000)
            .wrapping_add(byond_version),
    )
}

/// Apply the additive key contribution carried in the server handshake.
pub fn add_server_key_contribution(key: u32, contribution: u32) -> u32 {
    key.wrapping_add(contribution)
}

/// Stateful RUNSUB transformer documented by public interoperability research.
///
/// The checksum is over plaintext bytes and is carried between calls. Each
/// encoded message has the resulting checksum appended without encryption.
/// Callers must establish the correct initial state from the session state
/// machine; this type intentionally does not guess it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RunsubState {
    pub key: u32,
    pub checksum: u8,
}

impl RunsubState {
    pub const fn new(key: u32, checksum: u8) -> Self {
        Self { key, checksum }
    }

    pub fn encrypt_message(&mut self, plaintext: &[u8]) -> Vec<u8> {
        let mut output = Vec::with_capacity(plaintext.len() + 1);
        for &byte in plaintext {
            let offset = self
                .checksum
                .wrapping_add((self.key >> (u32::from(self.checksum) % 32)) as u8);
            output.push(byte.wrapping_add(offset));
            self.checksum = self.checksum.wrapping_add(byte);
        }
        output.push(self.checksum);
        output
    }

    pub fn decrypt_message(&mut self, encoded: &[u8]) -> Result<Vec<u8>, DecodeError> {
        let (&received_checksum, ciphertext) = encoded
            .split_last()
            .ok_or(DecodeError::RunsubMissingChecksum)?;
        let initial_checksum = self.checksum;
        let mut plaintext = Vec::with_capacity(ciphertext.len());
        for &byte in ciphertext {
            let offset = self
                .checksum
                .wrapping_add((self.key >> (u32::from(self.checksum) % 32)) as u8);
            let decrypted = byte.wrapping_sub(offset);
            plaintext.push(decrypted);
            self.checksum = self.checksum.wrapping_add(decrypted);
        }
        if received_checksum != self.checksum {
            let expected = self.checksum;
            self.checksum = initial_checksum;
            return Err(DecodeError::RunsubChecksumMismatch {
                expected,
                actual: received_checksum,
            });
        }
        Ok(plaintext)
    }
}

/// Whether a word terminates the first documented server-handshake padding run.
pub fn terminates_server_handshake_padding_one(word: u32) -> bool {
    word.wrapping_add(0x71bd_632f) & 0x0400_8000 == 0
}

/// Whether a word terminates the second documented server-handshake padding run.
pub fn terminates_server_handshake_padding_two(word: u32) -> bool {
    word.wrapping_add(0x17db_36e3) & 0x0040_2000 == 0
}

/// Decoded plaintext of the server's interactive `0x0001` reply.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InteractiveServerHandshake<'a> {
    pub byond_version: u32,
    pub minimum_version: u32,
    pub is_permanent_port: u8,
    pub dmb_flags_has_ex: u8,
    pub unknown: u8,
    /// Whole little-endian words, including the terminating word.
    pub first_padding: &'a [u8],
    pub key_contribution: u32,
    /// Whole little-endian words, including the terminating word.
    pub second_padding: &'a [u8],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PermanentPortFlag {
    Dynamic,
    Permanent,
    Unknown(u8),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DmbExFlag {
    Absent,
    Present,
    Unknown(u8),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PinnedServerHandshakeCompatibilityError {
    WrongVersion(u32),
    MinimumVersionAboveTarget(u32),
    InvalidPermanentPortFlag(u8),
    InvalidDmbExFlag(u8),
    ExtendedIdsUnsupported,
}

/// Version-gated capability byte in the pinned server handshake.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ServerHandshakeCapabilities5161687 {
    pub raw: u8,
}

impl ServerHandshakeCapabilities5161687 {
    /// Selects the alternate-width ID readers throughout the pinned client.
    pub const EXTENDED_IDS: u8 = 0x02;
    /// Raw byte present in every retained 516.1687 server handshake. Bit zero
    /// remains semantically unnamed; this constant is a provenance profile.
    pub const PINNED_OBSERVED: u8 = 0x01;

    pub const fn uses_extended_ids(self) -> bool {
        self.raw & Self::EXTENDED_IDS != 0
    }

    pub const fn retained_unknown_bits(self) -> u8 {
        self.raw & !Self::EXTENDED_IDS
    }

    pub const fn matches_pinned_observed(self) -> bool {
        self.raw == Self::PINNED_OBSERVED
    }
}

impl InteractiveServerHandshake<'_> {
    pub const fn permanent_port_flag(self) -> PermanentPortFlag {
        match self.is_permanent_port {
            0 => PermanentPortFlag::Dynamic,
            1 => PermanentPortFlag::Permanent,
            value => PermanentPortFlag::Unknown(value),
        }
    }
    pub const fn dmb_ex_flag(self) -> DmbExFlag {
        match self.dmb_flags_has_ex {
            0 => DmbExFlag::Absent,
            1 => DmbExFlag::Present,
            value => DmbExFlag::Unknown(value),
        }
    }

    pub const fn capabilities(self) -> ServerHandshakeCapabilities5161687 {
        ServerHandshakeCapabilities5161687 { raw: self.unknown }
    }

    /// Validate against RustyDream's normal-width 516.1687 packet codecs.
    pub const fn validate_516_1687(self) -> Result<Self, PinnedServerHandshakeCompatibilityError> {
        if self.byond_version != 516 {
            return Err(PinnedServerHandshakeCompatibilityError::WrongVersion(
                self.byond_version,
            ));
        }
        if self.minimum_version > 516 {
            return Err(
                PinnedServerHandshakeCompatibilityError::MinimumVersionAboveTarget(
                    self.minimum_version,
                ),
            );
        }
        if matches!(self.permanent_port_flag(), PermanentPortFlag::Unknown(_)) {
            return Err(
                PinnedServerHandshakeCompatibilityError::InvalidPermanentPortFlag(
                    self.is_permanent_port,
                ),
            );
        }
        if matches!(self.dmb_ex_flag(), DmbExFlag::Unknown(_)) {
            return Err(PinnedServerHandshakeCompatibilityError::InvalidDmbExFlag(
                self.dmb_flags_has_ex,
            ));
        }
        if self.capabilities().uses_extended_ids() {
            return Err(PinnedServerHandshakeCompatibilityError::ExtendedIdsUnsupported);
        }
        Ok(self)
    }
}

pub const DEFAULT_MAX_HANDSHAKE_PADDING_WORDS: usize = 4096;

/// Parse decrypted server-handshake bytes using the two publicly documented
/// padding predicates. This parser accepts variable padding lengths; 516.1687
/// has been observed with a 47-byte plaintext, not the older documented size.
pub fn decode_interactive_server_handshake_plaintext(
    plaintext: &[u8],
) -> Result<InteractiveServerHandshake<'_>, DecodeError> {
    decode_interactive_server_handshake_plaintext_with_limit(
        plaintext,
        DEFAULT_MAX_HANDSHAKE_PADDING_WORDS,
    )
}

pub fn decode_interactive_server_handshake_plaintext_with_limit(
    plaintext: &[u8],
    maximum_padding_words: usize,
) -> Result<InteractiveServerHandshake<'_>, DecodeError> {
    if plaintext.len() < 11 {
        return Err(DecodeError::InvalidInteractiveServerHandshake);
    }
    let read_u32 = |offset: usize| {
        u32::from_le_bytes(
            plaintext[offset..offset + 4]
                .try_into()
                .expect("bounds checked before reading"),
        )
    };
    let consume_padding =
        |mut offset: usize, predicate: fn(u32) -> bool| -> Result<usize, DecodeError> {
            let mut words = 0usize;
            loop {
                if words >= maximum_padding_words {
                    return Err(DecodeError::InvalidInteractiveServerHandshake);
                }
                if plaintext.len().saturating_sub(offset) < 4 {
                    return Err(DecodeError::InvalidInteractiveServerHandshake);
                }
                let word = read_u32(offset);
                offset += 4;
                words += 1;
                if predicate(word) {
                    return Ok(offset);
                }
            }
        };

    let first_end = consume_padding(11, terminates_server_handshake_padding_one)?;
    if plaintext.len().saturating_sub(first_end) < 4 {
        return Err(DecodeError::InvalidInteractiveServerHandshake);
    }
    let key_contribution = read_u32(first_end);
    let second_start = first_end + 4;
    let second_end = consume_padding(second_start, terminates_server_handshake_padding_two)?;
    if second_end != plaintext.len() {
        return Err(DecodeError::InvalidInteractiveServerHandshake);
    }

    Ok(InteractiveServerHandshake {
        byond_version: read_u32(0),
        minimum_version: read_u32(4),
        is_permanent_port: plaintext[8],
        dmb_flags_has_ex: plaintext[9],
        unknown: plaintext[10],
        first_padding: &plaintext[11..first_end],
        key_contribution,
        second_padding: &plaintext[second_start..second_end],
    })
}

fn valid_padding(words: &[u32], predicate: fn(u32) -> bool) -> bool {
    !words.is_empty()
        && words[..words.len() - 1]
            .iter()
            .copied()
            .all(|word| !predicate(word))
        && predicate(words[words.len() - 1])
}

/// Consume candidate words through the first predicate terminator using an
/// explicit production bound.
pub fn generate_server_handshake_padding<I>(
    candidates: I,
    maximum_words: usize,
    terminates: fn(u32) -> bool,
) -> Result<Vec<u32>, DecodeError>
where
    I: IntoIterator<Item = u32>,
{
    if maximum_words == 0 || maximum_words > DEFAULT_MAX_HANDSHAKE_PADDING_WORDS {
        return Err(DecodeError::InvalidInteractiveServerHandshake);
    }
    let mut words = Vec::new();
    for word in candidates.into_iter().take(maximum_words) {
        words.push(word);
        if terminates(word) {
            return Ok(words);
        }
    }
    Err(DecodeError::InvalidInteractiveServerHandshake)
}

/// Encode a 516-style server handshake using caller-supplied padding words.
///
/// This does not generate or guess padding. It validates that each supplied
/// run has exactly one terminating final word, encrypts with checksum zero, and
/// includes the resulting checksum in the declared payload length as observed
/// in the official 516.1687 capture.
#[allow(clippy::too_many_arguments)]
pub fn encode_interactive_server_handshake(
    key: u32,
    byond_version: u32,
    minimum_version: u32,
    is_permanent_port: u8,
    dmb_flags_has_ex: u8,
    unknown: u8,
    first_padding: &[u32],
    key_contribution: u32,
    second_padding: &[u32],
) -> Result<Vec<u8>, DecodeError> {
    if first_padding.len() > DEFAULT_MAX_HANDSHAKE_PADDING_WORDS
        || second_padding.len() > DEFAULT_MAX_HANDSHAKE_PADDING_WORDS
        || !valid_padding(first_padding, terminates_server_handshake_padding_one)
        || !valid_padding(second_padding, terminates_server_handshake_padding_two)
    {
        return Err(DecodeError::InvalidInteractiveServerHandshake);
    }
    let plaintext_len = 11usize
        .checked_add(first_padding.len().saturating_mul(4))
        .and_then(|len| len.checked_add(4))
        .and_then(|len| len.checked_add(second_padding.len().saturating_mul(4)))
        .ok_or(DecodeError::InvalidInteractiveServerHandshake)?;
    let mut plaintext = Vec::with_capacity(plaintext_len);
    plaintext.extend_from_slice(&byond_version.to_le_bytes());
    plaintext.extend_from_slice(&minimum_version.to_le_bytes());
    plaintext.extend_from_slice(&[is_permanent_port, dmb_flags_has_ex, unknown]);
    for word in first_padding {
        plaintext.extend_from_slice(&word.to_le_bytes());
    }
    plaintext.extend_from_slice(&key_contribution.to_le_bytes());
    for word in second_padding {
        plaintext.extend_from_slice(&word.to_le_bytes());
    }

    let mut runsub = RunsubState::new(key, 0);
    let encoded = runsub.encrypt_message(&plaintext);
    let encoded_len =
        u16::try_from(encoded.len()).map_err(|_| DecodeError::InvalidInteractiveServerHandshake)?;
    let mut frame = Vec::with_capacity(4 + encoded.len());
    frame.extend_from_slice(&INTERACTIVE_HANDSHAKE_TYPE.to_be_bytes());
    frame.extend_from_slice(&encoded_len.to_be_bytes());
    frame.extend_from_slice(&encoded);
    Ok(frame)
}

/// Exact field and padding selection observed in the controlled official
/// 516.1687 login corpus. This provides a deterministic interoperability probe,
/// not a claim about padding randomness or production authentication safety.
pub const PINNED_516_1687_SERVER_KEY_CONTRIBUTION: u32 = 0x26e6_95b6;

pub fn pinned_516_1687_session_key(client_key: u32) -> u32 {
    add_server_key_contribution(client_key, PINNED_516_1687_SERVER_KEY_CONTRIBUTION)
}

pub fn encode_pinned_516_1687_server_handshake(client_key: u32) -> Result<Vec<u8>, DecodeError> {
    encode_interactive_server_handshake(
        client_key,
        516,
        490,
        1,
        1,
        1,
        &[0x561d_1ce9, 0x7b3f_e7cd, 0x71e3_1622],
        PINNED_516_1687_SERVER_KEY_CONTRIBUTION,
        &[
            0x06e6_e198,
            0x4e8e_4116,
            0x9ce7_3688,
            0xd434_f520,
            0x52da_e768,
        ],
    )
}

pub const CACHE_LIST_TYPE: u16 = 0x000e;
pub const REGISTER_VERB_TYPE: u16 = 0x0011;
pub const INITIALIZATION_COMPLETE_TYPE: u16 = 0x0018;
pub const INCOMING_TEXT_TYPE: u16 = 0x0027;
pub const SERVER_INFORMATION_TYPE: u16 = 0x0072;
pub const BROWSER_CONTENT_TYPE: u16 = 0x0084;
pub const TARGETED_OUTPUT_TYPE: u16 = 0x00a7;
pub const WINSET_TYPE: u16 = 0x00a8;
/// Server-supplied skin/interface definition used by the client to install
/// windows, controls, and macros.
pub const INTERFACE_DEFINITION_TYPE: u16 = 0x00af;
pub const SOUND_COMMAND_TYPE: u16 = 0x006d;
pub const RESOURCE_NAME_TYPE: u16 = 0x00fe;
pub const CLIENT_PHASE_ONE_TYPE: u16 = 0x001a;
pub const CLIENT_PHASE_TWO_ACK_TYPE: u16 = 0x00b7;
pub const CLIENT_VIEW_READY_TYPE: u16 = 0x000b;
pub const CLIENT_INPUT_STATE_TYPE: u16 = 0x000d;
pub const CLIENT_INITIALIZATION_ACK_TYPE: u16 = 0x0019;
pub const DEFAULT_MAX_IGNORED_ACKNOWLEDGEMENT_EXTENSION_LEN: usize = 4096;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AcknowledgementPayloadKind<'a> {
    Canonical,
    IgnoredExtension(&'a [u8]),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClientAcknowledgement<'a> {
    /// Bytes accepted but not consumed by the pinned receiver handler.
    pub ignored_extension: &'a [u8],
}

impl<'a> ClientAcknowledgement<'a> {
    pub const fn kind(self) -> AcknowledgementPayloadKind<'a> {
        if self.ignored_extension.is_empty() {
            AcknowledgementPayloadKind::Canonical
        } else {
            AcknowledgementPayloadKind::IgnoredExtension(self.ignored_extension)
        }
    }
}

pub fn decode_client_acknowledgement(
    payload: &[u8],
) -> Result<ClientAcknowledgement<'_>, DecodeError> {
    decode_client_acknowledgement_with_limit(
        payload,
        DEFAULT_MAX_IGNORED_ACKNOWLEDGEMENT_EXTENSION_LEN,
    )
}

pub fn decode_client_acknowledgement_with_limit(
    payload: &[u8],
    maximum_extension_len: usize,
) -> Result<ClientAcknowledgement<'_>, DecodeError> {
    if payload.len() > maximum_extension_len {
        return Err(DecodeError::FrameTooLarge {
            declared: payload.len(),
            maximum: maximum_extension_len,
        });
    }
    Ok(ClientAcknowledgement {
        ignored_extension: payload,
    })
}

pub fn encode_client_acknowledgement_payload(
    value: ClientAcknowledgement<'_>,
) -> Result<Vec<u8>, DecodeError> {
    decode_client_acknowledgement(value.ignored_extension)?;
    Ok(value.ignored_extension.to_vec())
}
/// Client acknowledgement/selection of a zero-based `0x00fe` resource registration.
pub const CLIENT_RESOURCE_REGISTRATION_TYPE: u16 = 0x003c;
/// Client request to terminate an interactive session.
pub const CLIENT_QUIT_TYPE: u16 = 0x0000;
/// Server disconnect/rejection frame; direction distinguishes it from client quit.
pub const SERVER_DISCONNECT_TYPE: u16 = 0x0000;
/// Client request to invoke an index previously installed by `0x0011`.
pub const CLIENT_INVOKE_VERB_TYPE: u16 = 0x0002;
/// Client browser-link request delivered to `client.Topic()`.
pub const CLIENT_TOPIC_TYPE: u16 = 0x0081;
pub const SERVER_PHASE_TWO_TYPE: u16 = 0x003b;
pub const SERVER_PHASE_THREE_TYPE: u16 = 0x00ef;
pub const MAP_INITIALIZATION_TYPE: u16 = 0x0007;
pub const ATOM_LIFECYCLE_TYPE: u16 = 0x0008;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServerDisconnectCode {
    Clean,
    RejectedPacket,
    InvalidInitialization,
    InvalidChecksum,
    Unknown(u16),
}

impl ServerDisconnectCode {
    /// Every pinned-client `0x0000` branch terminates the interactive session;
    /// the code only selects the diagnostic shown while closing.
    pub const fn closes_session(self) -> bool {
        true
    }
}

pub fn decode_server_disconnect(payload: &[u8]) -> Result<ServerDisconnectCode, DecodeError> {
    if payload.len() != 2 {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    Ok(
        match u16::from_le_bytes(payload.try_into().expect("length checked")) {
            0 => ServerDisconnectCode::Clean,
            2 => ServerDisconnectCode::RejectedPacket,
            6 => ServerDisconnectCode::InvalidInitialization,
            11 => ServerDisconnectCode::InvalidChecksum,
            value => ServerDisconnectCode::Unknown(value),
        },
    )
}

pub fn encode_server_disconnect_payload(code: ServerDisconnectCode) -> [u8; 2] {
    let value = match code {
        ServerDisconnectCode::Clean => 0,
        ServerDisconnectCode::RejectedPacket => 2,
        ServerDisconnectCode::InvalidInitialization => 6,
        ServerDisconnectCode::InvalidChecksum => 11,
        ServerDisconnectCode::Unknown(value) => value,
    };
    value.to_le_bytes()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HandshakeRejectionReason {
    /// The client handshake did not contain the required baseline fields.
    BaselineTooShort,
    /// Retain target-unobserved reason values without assigning semantics.
    Unknown(u16),
}

impl HandshakeRejectionReason {
    pub const fn wire_value(self) -> u16 {
        match self {
            Self::BaselineTooShort => 5,
            Self::Unknown(value) => value,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HandshakeRejection {
    pub reason: HandshakeRejectionReason,
    pub minimum_version: u32,
}

impl HandshakeRejection {
    /// The pinned Dream Seeker treats this pre-key form as terminal.
    pub const fn closes_session(self) -> bool {
        true
    }
}

/// Decode the unencrypted six-byte server `0x0000` rejection used before keys exist.
pub fn decode_handshake_rejection(payload: &[u8]) -> Result<HandshakeRejection, DecodeError> {
    if payload.len() != 6 {
        return Err(DecodeError::InvalidInteractiveHandshake);
    }
    Ok(HandshakeRejection {
        reason: match u16::from_le_bytes(payload[..2].try_into().expect("length checked")) {
            5 => HandshakeRejectionReason::BaselineTooShort,
            value => HandshakeRejectionReason::Unknown(value),
        },
        minimum_version: u32::from_le_bytes(payload[2..].try_into().expect("length checked")),
    })
}

pub fn encode_handshake_rejection_payload(value: HandshakeRejection) -> [u8; 6] {
    let mut payload = [0; 6];
    payload[..2].copy_from_slice(&value.reason.wire_value().to_le_bytes());
    payload[2..].copy_from_slice(&value.minimum_version.to_le_bytes());
    payload
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ServerPhaseTwo5161687 {
    /// Set in two worlds overriding `client.Click()`, and clear in isolated
    /// `client.North()` and default-client controls.
    pub custom_click_handler: bool,
    /// One for each initialization resource/bundle advertised by `0x000e`.
    pub initialization_resource_count: u32,
    pub icon_resource_present: bool,
    pub feature_flags: u16,
    /// Fixed NUL-terminated command category observed in every 516.1687
    /// phase-two sample. Kept as bytes because BYOND strings are not UTF-8.
    pub command_category: [u8; 9],
    /// Complete capture-backed body. Unknown fields are retained losslessly.
    pub raw_payload: [u8; 41],
}

/// Extract fields independently varied by custom-interface and zero/one/two
/// resource fixtures. Unassigned bytes remain available losslessly.
pub fn decode_server_phase_two_516_1687(
    payload: &[u8],
) -> Result<ServerPhaseTwo5161687, DecodeError> {
    // The 45-byte form: mouse word bit 0x8000 says a u32 follows the flags (`/client/MouseMove`, `MouseWheel`).
    let payload: std::borrow::Cow<[u8]> = if payload.len() == 45
        && u16::from_le_bytes([payload[14], payload[15]]) & ServerPhaseTwo5161687::MOUSE_EXTENSION != 0
    {
        let mut base = payload[..16].to_vec();
        base.extend_from_slice(&payload[20..]);
        std::borrow::Cow::Owned(base)
    } else {
        std::borrow::Cow::Borrowed(payload)
    };
    if payload.len() != 41 || payload[0] > 1 || payload[1] > 1 || payload[3] > 1 || payload[31] != 0
    {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    Ok(ServerPhaseTwo5161687 {
        custom_click_handler: payload[0] != 0,
        initialization_resource_count: u32::from_le_bytes(
            payload[8..12].try_into().expect("length checked"),
        ),
        icon_resource_present: payload[3] != 0,
        feature_flags: u16::from_le_bytes(payload[12..14].try_into().expect("length checked")),
        command_category: payload[23..32].try_into().expect("length checked"),
        raw_payload: payload[..].try_into().expect("length checked"),
    })
}

/// The extension word of a 45-byte phase two (`None` in the 41-byte form).
pub fn decode_server_phase_two_extension_516_1687(payload: &[u8]) -> Option<u32> {
    (payload.len() == 45 && u16::from_le_bytes([payload[14], payload[15]]) & ServerPhaseTwo5161687::MOUSE_EXTENSION != 0)
        .then(|| u32::from_le_bytes(payload[16..20].try_into().expect("length checked")))
}

/// Encode phase two with its mouse extension word: the 41-byte body, and when `extension` is set the 45-byte form (mouse word
/// bit 0x8000, the u32 after the flags).
pub fn encode_server_phase_two_with_extension_516_1687(value: ServerPhaseTwo5161687, extension: Option<u32>) -> Vec<u8> {
    let mut base = encode_server_phase_two_516_1687(value);
    let Some(ext) = extension else { return base.to_vec() };
    let word = u16::from_le_bytes([base[14], base[15]]) | ServerPhaseTwo5161687::MOUSE_EXTENSION;
    base[14..16].copy_from_slice(&word.to_le_bytes());
    let mut out = base[..16].to_vec();
    out.extend_from_slice(&ext.to_le_bytes());
    out.extend_from_slice(&base[16..]);
    out
}

/// Re-encode phase two while preserving fields whose semantics are not yet
/// established and applying all typed fields to their proven offsets.
pub fn encode_server_phase_two_516_1687(value: ServerPhaseTwo5161687) -> [u8; 41] {
    let mut payload = value.raw_payload;
    payload[0] = u8::from(value.custom_click_handler);
    payload[3] = u8::from(value.icon_resource_present);
    payload[8..12].copy_from_slice(&value.initialization_resource_count.to_le_bytes());
    payload[12..14].copy_from_slice(&value.feature_flags.to_le_bytes());
    payload[23..32].copy_from_slice(&value.command_category);
    payload[31] = 0;
    payload
}

impl ServerPhaseTwo5161687 {
    /// Bytes 14..16, the mouse procs the world defines (DreamDaemon 516.1687, one probe world per proc,
    /// `runtime/docs/net-threads.md` "Mouse"): the client sends only the mouse events these name.
    pub const MOUSE_UP: u16 = 0x0020;
    pub const MOUSE_DOWN: u16 = 0x0040;
    pub const MOUSE_DROP: u16 = 0x0080;
    pub const MOUSE_DRAG: u16 = 0x0100;
    /// `/client/MouseEntered` or `MouseExited` (an `/atom` override alone sets nothing).
    pub const MOUSE_HOVER: u16 = 0x0200;
    /// A u32 follows the flags: 1 `/client/MouseMove`, 2 `/client/MouseWheel`.
    pub const MOUSE_EXTENSION: u16 = 0x8000;
    pub const EXTENSION_MOUSE_MOVE: u32 = 1;
    pub const EXTENSION_MOUSE_WHEEL: u32 = 2;
    /// Feature bit of a `DblClick()` override (with byte 1 set).
    pub const FEATURE_CUSTOM_DBLCLICK_PROC: u16 = 0x0008;

    /// The mouse word (bytes 14..16).
    pub fn mouse_procs(self) -> u16 {
        u16::from_le_bytes([self.raw_payload[14], self.raw_payload[15]])
    }

    pub fn set_mouse_procs(&mut self, word: u16) {
        self.raw_payload[14..16].copy_from_slice(&word.to_le_bytes());
    }

    /// Correlates with an overridden built-in movement/input proc.
    pub const FEATURE_CUSTOM_INPUT_PROC: u16 = 0x0200;
    /// Correlates specifically with an overridden `client.Click()` proc.
    pub const FEATURE_CUSTOM_CLICK_PROC: u16 = 0x0004;
    /// This bit is clear in the `client.authenticate = 1` differential and set
    /// in the otherwise identical unauthenticated fixture.
    pub const FEATURE_AUTHENTICATION_DISABLED: u16 = 0x8000;
    pub const KNOWN_FEATURE_MASK: u16 = Self::FEATURE_CUSTOM_INPUT_PROC
        | Self::FEATURE_CUSTOM_CLICK_PROC
        | Self::FEATURE_AUTHENTICATION_DISABLED;

    pub const fn flags(self) -> PhaseTwoFeatureFlags {
        PhaseTwoFeatureFlags(self.feature_flags)
    }

    pub fn has_custom_input_proc(self) -> bool {
        self.feature_flags & Self::FEATURE_CUSTOM_INPUT_PROC != 0
    }

    pub fn has_custom_click_proc(self) -> bool {
        self.feature_flags & Self::FEATURE_CUSTOM_CLICK_PROC != 0
    }

    pub fn authentication_disabled(self) -> bool {
        self.feature_flags & Self::FEATURE_AUTHENTICATION_DISABLED != 0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PhaseTwoFeatureFlags(pub u16);

impl PhaseTwoFeatureFlags {
    pub const fn custom_input_proc(self) -> bool {
        self.0 & ServerPhaseTwo5161687::FEATURE_CUSTOM_INPUT_PROC != 0
    }
    pub const fn custom_click_proc(self) -> bool {
        self.0 & ServerPhaseTwo5161687::FEATURE_CUSTOM_CLICK_PROC != 0
    }
    pub const fn authentication_disabled(self) -> bool {
        self.0 & ServerPhaseTwo5161687::FEATURE_AUTHENTICATION_DISABLED != 0
    }
    pub const fn unknown_bits(self) -> u16 {
        self.0 & !ServerPhaseTwo5161687::KNOWN_FEATURE_MASK
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ServerPhaseThree5161687<'a> {
    /// Resource id of the custom interface, or `u32::MAX` without one.
    pub interface_resource_id: u32,
    /// Caller-supplied `world.hub`, repeated after the interface resource id.
    pub world_hub: &'a str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InterfaceResourceSelection {
    Default,
    Resource(u32),
}

impl ServerPhaseThree5161687<'_> {
    pub const fn default_interface() -> Self {
        Self {
            interface_resource_id: u32::MAX,
            world_hub: "",
        }
    }

    pub const fn custom_interface(
        resource_id: u32,
        world_hub: &str,
    ) -> ServerPhaseThree5161687<'_> {
        ServerPhaseThree5161687 {
            interface_resource_id: resource_id,
            world_hub,
        }
    }

    pub const fn selection(self) -> InterfaceResourceSelection {
        if self.interface_resource_id == u32::MAX {
            InterfaceResourceSelection::Default
        } else {
            InterfaceResourceSelection::Resource(self.interface_resource_id)
        }
    }
}

pub fn decode_server_phase_three_516_1687(
    payload: &[u8],
) -> Result<ServerPhaseThree5161687<'_>, DecodeError> {
    if payload.len() < 7 || payload[payload.len() - 2..] != [0, 0] {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    let hub_end = payload[4..]
        .iter()
        .position(|byte| *byte == 0)
        .map(|offset| offset + 4)
        .ok_or(DecodeError::InvalidInitializationPacket)?;
    if hub_end + 3 != payload.len() {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    Ok(ServerPhaseThree5161687 {
        interface_resource_id: u32::from_le_bytes(payload[..4].try_into().expect("length checked")),
        world_hub: std::str::from_utf8(&payload[4..hub_end])
            .map_err(|_| DecodeError::InvalidInitializationPacket)?,
    })
}

pub fn encode_server_phase_three_516_1687(
    value: ServerPhaseThree5161687<'_>,
) -> Result<Vec<u8>, DecodeError> {
    if value.world_hub.as_bytes().contains(&0) {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    let mut out = Vec::with_capacity(7 + value.world_hub.len());
    out.extend_from_slice(&value.interface_resource_id.to_le_bytes());
    out.extend_from_slice(value.world_hub.as_bytes());
    out.extend_from_slice(&[0, 0, 0]);
    Ok(out)
}

/// Decode the capture-backed four-byte `0x003c` registration index.
pub fn decode_client_resource_registration(payload: &[u8]) -> Result<u32, DecodeError> {
    if payload.len() != 4 {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    Ok(u32::from_le_bytes(
        payload.try_into().expect("length checked"),
    ))
}

pub fn encode_client_resource_registration_payload(registration_index: u32) -> [u8; 4] {
    registration_index.to_le_bytes()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InterfaceDefinition<'a> {
    /// The world's compiled interface: the `.dmf` text byte for byte (DreamDaemon reads it from the `.rsc`; the
    /// FluffStation capture's is `interface/skin.dmf` exactly). Empty selects the client's built-in interface.
    pub definition: &'a [u8],
    pub encoding: InterfaceDefinitionEncoding<'a>,
    /// `world.hub`, after the definition (`interface_probe.dm`: `Probe.interfaceprobe`; the game's `Exadv1.spacestation13`).
    pub hub: &'a str,
}

/// Receiver-selected `0x00af` content mode. There is no discriminator byte:
/// the pinned client selects its built-in interface only when the raw DMF
/// region is empty.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InterfaceDefinitionMode {
    Default,
    RawDmf,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InterfaceDefinitionEncoding<'a> {
    Default,
    Text(&'a str),
    LegacyBytes(&'a [u8]),
}

impl InterfaceDefinition<'_> {
    pub const fn mode(&self) -> InterfaceDefinitionMode {
        if self.definition.is_empty() {
            InterfaceDefinitionMode::Default
        } else {
            InterfaceDefinitionMode::RawDmf
        }
    }
}

pub const DEFAULT_MAX_INTERFACE_DEFINITION_LEN: usize = 4 * 1024 * 1024;
/// Reserved terminal word consumed separately by the pinned receiver. No
/// capture or static branch supports a non-zero bit.
pub const INTERFACE_DEFINITION_RESERVED_WORD: u32 = 0;

/// Decode the capture-backed `0x00af` form: the definition, NUL, `world.hub`, NUL, two zero bytes. A world without a hub
/// (the stock default interface and the controlled custom DMF captures) ends in four zeros; `interface_probe.dm` and the
/// FluffStation login carry their hub there.
pub fn decode_interface_definition(payload: &[u8]) -> Result<InterfaceDefinition<'_>, DecodeError> {
    decode_interface_definition_with_limit(payload, DEFAULT_MAX_INTERFACE_DEFINITION_LEN)
}

pub fn decode_interface_definition_with_limit(
    payload: &[u8],
    maximum_definition_len: usize,
) -> Result<InterfaceDefinition<'_>, DecodeError> {
    let definition_len = payload
        .iter()
        .position(|&byte| byte == 0)
        .ok_or(DecodeError::InvalidInitializationPacket)?;
    if definition_len > maximum_definition_len {
        return Err(DecodeError::FrameTooLarge {
            declared: definition_len,
            maximum: maximum_definition_len,
        });
    }
    let rest = &payload[definition_len + 1..];
    let hub_len = rest
        .iter()
        .position(|&byte| byte == 0)
        .ok_or(DecodeError::InvalidInitializationPacket)?;
    if rest[hub_len + 1..] != [0, 0] {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    let hub = std::str::from_utf8(&rest[..hub_len]).map_err(|_| DecodeError::InvalidInitializationPacket)?;
    let definition = &payload[..definition_len];
    let encoding = if definition.is_empty() {
        InterfaceDefinitionEncoding::Default
    } else if let Ok(text) = std::str::from_utf8(definition) {
        InterfaceDefinitionEncoding::Text(text)
    } else {
        InterfaceDefinitionEncoding::LegacyBytes(definition)
    };
    Ok(InterfaceDefinition {
        definition,
        encoding,
        hub,
    })
}

pub fn encode_interface_definition_payload(definition: &[u8]) -> Vec<u8> {
    encode_world_interface_payload(definition, "")
}

/// `0x00af` for a world with a hub: the definition, NUL, `world.hub`, NUL, two zero bytes.
pub fn encode_world_interface_payload(definition: &[u8], hub: &str) -> Vec<u8> {
    let mut payload = Vec::with_capacity(definition.len() + hub.len() + 4);
    payload.extend_from_slice(definition);
    payload.push(0);
    payload.extend_from_slice(hub.as_bytes());
    payload.extend_from_slice(&[0; 3]);
    payload
}

pub fn encode_interface_definition_payload_with_limit(
    definition: &[u8],
    maximum_definition_len: usize,
) -> Result<Vec<u8>, crate::codec::WireError> {
    if definition.len() > maximum_definition_len {
        return Err(crate::codec::WireError::LengthLimit {
            length: definition.len(),
            maximum: maximum_definition_len,
        });
    }
    Ok(encode_interface_definition_payload(definition))
}

/// Encode a semantic interface mode without requiring callers to manually
/// reproduce the raw-DMF/four-zero framing rule.
pub fn encode_interface_definition_encoding_with_limit(
    encoding: InterfaceDefinitionEncoding<'_>,
    maximum_definition_len: usize,
) -> Result<Vec<u8>, crate::codec::WireError> {
    let definition = match encoding {
        InterfaceDefinitionEncoding::Default => &[][..],
        InterfaceDefinitionEncoding::Text(text) => text.as_bytes(),
        InterfaceDefinitionEncoding::LegacyBytes(bytes) => bytes,
    };
    encode_interface_definition_payload_with_limit(definition, maximum_definition_len)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AtomRemovalBatch<'a> {
    pub records: &'a [u8],
    pub fixed_tail: [u8; 10],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AtomRemovalRecord {
    pub slot: u32,
    pub reference: u16,
}

pub fn decode_atom_removal_record(record: &[u8]) -> Result<AtomRemovalRecord, DecodeError> {
    if record.len() != 6 {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    Ok(AtomRemovalRecord {
        slot: u32::from_le_bytes(record[..4].try_into().expect("length checked")),
        reference: u16::from_le_bytes(record[4..].try_into().expect("length checked")),
    })
}

impl AtomRemovalBatch<'_> {
    pub fn record_count(&self) -> usize {
        self.records.len() / 6
    }
}

/// Decode the removal subtype of `0x0008`. Controlled one/two-object probes
/// prove six bytes per removed atom and a stable ten-byte trailer.
pub fn decode_atom_removal_batch(payload: &[u8]) -> Result<AtomRemovalBatch<'_>, DecodeError> {
    if payload.len() < 18 || payload[0..2] != [1, 1] || !(payload.len() - 12).is_multiple_of(6) {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    let records_end = payload.len() - 10;
    Ok(AtomRemovalBatch {
        records: &payload[2..records_end],
        fixed_tail: payload[records_end..].try_into().expect("length checked"),
    })
}

pub fn encode_atom_removal_batch_payload(
    value: AtomRemovalBatch<'_>,
) -> Result<Vec<u8>, DecodeError> {
    if value.records.is_empty() || !value.records.len().is_multiple_of(6) {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    let mut payload = Vec::with_capacity(12 + value.records.len());
    payload.extend_from_slice(&[1, 1]);
    payload.extend_from_slice(value.records);
    payload.extend_from_slice(&value.fixed_tail);
    Ok(payload)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AtomCreationBatch<'a> {
    pub record_count: u8,
    pub records: &'a [u8],
    pub fixed_tail: [u8; 9],
}

/// Controlled zero-, one-, and two-atom initialization/creation captures
/// establish a three-byte header, 53 bytes per record, and a nine-byte trailer.
pub fn decode_atom_creation_batch(payload: &[u8]) -> Result<AtomCreationBatch<'_>, DecodeError> {
    if payload.len() < 12 || payload[0..2] != [1, 0] {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    let count = payload[2];
    if payload.len() != 12 + usize::from(count) * 53 {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    let end = payload.len() - 9;
    Ok(AtomCreationBatch {
        record_count: count,
        records: &payload[3..end],
        fixed_tail: payload[end..].try_into().expect("length checked"),
    })
}

pub fn encode_atom_creation_batch_payload(
    value: AtomCreationBatch<'_>,
) -> Result<Vec<u8>, DecodeError> {
    if value.records.len() != usize::from(value.record_count) * 53 {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    let mut out = Vec::with_capacity(12 + value.records.len());
    out.extend_from_slice(&[1, 0, value.record_count]);
    out.extend_from_slice(value.records);
    out.extend_from_slice(&value.fixed_tail);
    Ok(out)
}

/// Decode the reference from an initial-world atom record whose remaining
/// fields use the bootstrap layout rather than the ordinary creation layout.
/// Retained 516.1687 captures prove a zero-based slot word followed by a
/// non-zero atom reference in every 53-byte record.
pub fn decode_initial_atom_record_reference(
    record: &[u8],
    expected_slot: u32,
) -> Result<u16, DecodeError> {
    if record.len() != 53
        || u32::from_le_bytes(record[..4].try_into().expect("length checked")) != expected_slot
    {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    let reference = u16::from_le_bytes(record[4..6].try_into().expect("length checked"));
    if reference == 0 {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    Ok(reference)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AtomCreationRecordFields {
    /// Zero-based lifecycle slot paired with the reference in removal records.
    pub slot: u32,
    pub reference: u16,
    pub x_minus_one: u16,
    pub y_minus_one: u16,
    pub direction: u8,
    pub appearance_id: u32,
}

pub fn decode_atom_creation_record_fields(
    record: &[u8],
) -> Result<AtomCreationRecordFields, DecodeError> {
    if record.len() != 53 {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    let word = |at| u16::from_le_bytes([record[at], record[at + 1]]);
    let reference = word(4);
    if [17, 28, 36, 47].into_iter().any(|at| word(at) != reference) {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    Ok(AtomCreationRecordFields {
        slot: u32::from_le_bytes(record[..4].try_into().expect("length checked")),
        reference,
        x_minus_one: word(6),
        y_minus_one: word(8),
        direction: record[30],
        appearance_id: u32::from_le_bytes(record[38..42].try_into().expect("length checked")),
    })
}
pub const APPEARANCE_ASSIGNMENT_TYPE: u16 = 0x0009;
pub const APPEARANCE_DESCRIPTION_TYPE: u16 = 0x0026;
pub const VIEW_BOUNDS_TYPE: u16 = 0x003e;
/// Server tick interval, in milliseconds, duplicated on the wire.
pub const TICK_INTERVAL_TYPE: u16 = 0x0037;
pub const ICON_DIMENSIONS_TYPE: u16 = 0x00c8;
pub const VIEWPORT_UPDATE_TYPE: u16 = 0x006a;
pub const TURF_APPEARANCE_STREAM_TYPE: u16 = 0x0061;
pub const AREA_APPEARANCE_STREAM_TYPE: u16 = 0x0020;
pub const CLIENT_IMAGE_ADD_TYPE: u16 = 0x0033;
pub const CLIENT_IMAGE_REMOVE_TYPE: u16 = 0x0034;
pub const SCREEN_UPDATE_TYPE: u16 = 0x0076;
pub const ANIMATION_UPDATE_TYPE: u16 = 0x00f0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScreenUpdate<'a> {
    pub operation: u8,
    pub data: &'a [u8],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScreenOperation {
    Remove,
    Add,
    Unknown(u8),
}

impl ScreenUpdate<'_> {
    pub const fn operation_kind(self) -> ScreenOperation {
        match self.operation {
            1 => ScreenOperation::Remove,
            2 => ScreenOperation::Add,
            value => ScreenOperation::Unknown(value),
        }
    }
}

pub fn decode_screen_update(payload: &[u8]) -> Result<ScreenUpdate<'_>, DecodeError> {
    if payload.len() < 2 || usize::from(payload[1]) != payload.len() {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    Ok(ScreenUpdate {
        operation: payload[0],
        data: &payload[2..],
    })
}

pub fn decode_screen_updates(payload: &[u8]) -> Result<Vec<ScreenUpdate<'_>>, DecodeError> {
    let mut records = Vec::new();
    let mut offset = 0;
    while offset < payload.len() {
        if payload.len() < offset + 2 {
            return Err(DecodeError::InvalidInitializationPacket);
        }
        let end = usize::from(payload[offset + 1]);
        if end <= offset + 2 || end > payload.len() {
            return Err(DecodeError::InvalidInitializationPacket);
        }
        records.push(ScreenUpdate {
            operation: payload[offset],
            data: &payload[offset + 2..end],
        });
        offset = end;
    }
    Ok(records)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScreenAddition {
    pub control_word: u16,
    pub screen_index: u32,
    pub reference: u16,
    pub appearance_id: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScreenRemoval {
    pub screen_index: u32,
    /// Capture-invariant bytes whose internal field split remains unproven.
    pub fixed_trailer: [u8; 3],
}

pub const PINNED_SCREEN_REMOVAL_TRAILER_516_1687: [u8; 3] = [0, 1, 0];

impl ScreenRemoval {
    pub fn matches_pinned_516_1687(self) -> bool {
        self.fixed_trailer == PINNED_SCREEN_REMOVAL_TRAILER_516_1687
    }
}

pub fn decode_screen_removal(update: ScreenUpdate<'_>) -> Result<ScreenRemoval, DecodeError> {
    if update.operation != 1 || update.data.len() != 7 {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    Ok(ScreenRemoval {
        screen_index: u32::from_le_bytes(update.data[..4].try_into().expect("length checked")),
        fixed_trailer: update.data[4..].try_into().expect("length checked"),
    })
}

pub fn decode_screen_addition(update: ScreenUpdate<'_>) -> Result<ScreenAddition, DecodeError> {
    if update.operation != 2 || update.data.len() != 12 {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    Ok(ScreenAddition {
        control_word: u16::from_be_bytes(update.data[..2].try_into().expect("length checked")),
        screen_index: u32::from_le_bytes(update.data[2..6].try_into().expect("length checked")),
        reference: u16::from_le_bytes(update.data[6..8].try_into().expect("length checked")),
        appearance_id: u32::from_le_bytes(update.data[8..12].try_into().expect("length checked")),
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClientImageAdd<'a> {
    pub image_handle: u32,
    pub appearance_id: u32,
    pub data: &'a [u8],
}

pub fn decode_client_image_add(payload: &[u8]) -> Result<ClientImageAdd<'_>, DecodeError> {
    if payload.len() != 15 {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    Ok(ClientImageAdd {
        image_handle: u32::from_le_bytes(payload[..4].try_into().expect("length checked")),
        appearance_id: u32::from_le_bytes(payload[4..8].try_into().expect("length checked")),
        data: &payload[8..],
    })
}

pub fn decode_client_image_location_word(payload: &[u8]) -> Result<u32, DecodeError> {
    if payload.len() != 15 {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    Ok(u32::from_le_bytes(
        payload[9..13].try_into().expect("length checked"),
    ))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClientImageLocation {
    pub selector: u8,
    pub value: u32,
    pub reserved: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClientImageLocationSelector {
    Object,
    Mob,
    Turf,
    Unknown(u8),
}

/// Evidence-backed meaning of the selector/value pair. Object and Mob use an
/// implicit zero sentinel in every retained fixture; their value is not an
/// atom-reference namespace.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClientImageLocationTarget {
    ImplicitObject,
    ImplicitMob,
    TurfIndex(u32),
    Unknown { selector: u8, value: u32 },
}

impl ClientImageLocation {
    pub const fn typed_selector(self) -> ClientImageLocationSelector {
        match self.selector {
            1 => ClientImageLocationSelector::Object,
            2 => ClientImageLocationSelector::Mob,
            7 => ClientImageLocationSelector::Turf,
            value => ClientImageLocationSelector::Unknown(value),
        }
    }

    pub fn target(self) -> Result<ClientImageLocationTarget, DecodeError> {
        if self.reserved != 0 {
            return Err(DecodeError::InvalidInitializationPacket);
        }
        match self.typed_selector() {
            ClientImageLocationSelector::Object if self.value == 0 => {
                Ok(ClientImageLocationTarget::ImplicitObject)
            }
            ClientImageLocationSelector::Mob if self.value == 0 => {
                Ok(ClientImageLocationTarget::ImplicitMob)
            }
            ClientImageLocationSelector::Turf => {
                Ok(ClientImageLocationTarget::TurfIndex(self.value))
            }
            ClientImageLocationSelector::Unknown(selector) => {
                Ok(ClientImageLocationTarget::Unknown {
                    selector,
                    value: self.value,
                })
            }
            ClientImageLocationSelector::Object | ClientImageLocationSelector::Mob => {
                Err(DecodeError::InvalidInitializationPacket)
            }
        }
    }
}

pub fn decode_client_image_location(payload: &[u8]) -> Result<ClientImageLocation, DecodeError> {
    if payload.len() != 15 {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    Ok(ClientImageLocation {
        selector: payload[8],
        value: u32::from_le_bytes(payload[9..13].try_into().expect("length checked")),
        reserved: u16::from_le_bytes(payload[13..15].try_into().expect("length checked")),
    })
}

pub fn decode_client_image_tile_index(payload: &[u8]) -> Result<u32, DecodeError> {
    decode_client_image_location_word(payload)
}

pub fn decode_client_image_remove(payload: &[u8]) -> Result<u32, DecodeError> {
    if payload.len() != 4 {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    Ok(u32::from_le_bytes(
        payload.try_into().expect("length checked"),
    ))
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AnimationUpdate {
    /// Lossless capture-backed envelope. Typed fields below are projections of
    /// bytes within this header; retaining it avoids fabricating the still
    /// unnamed control words when the server re-emits a decoded packet.
    pub fixed_header: [u8; 14],
    pub reference: u16,
    pub active: bool,
    pub from_appearance: Option<u32>,
    pub to_appearance: Option<u32>,
    pub duration: Option<f32>,
    pub loop_count: Option<u32>,
    pub easing: Option<u8>,
    pub flags: Option<u8>,
    pub sequence: Option<u32>,
    /// Final two bytes of the active 38-byte form.
    pub active_trailer: Option<[u8; 2]>,
    /// Lossless additional step in the observed 66-byte parallel form.
    pub parallel_continuation: Option<[u8; 28]>,
    /// Lossless chained steps in the headless-captured RELATIVE/CONTINUE
    /// forms. Each step is exactly 20 bytes; field projections are available
    /// through [`SerialAnimationContinuation::steps`].
    pub serial_continuation: Option<SerialAnimationContinuation>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SerialAnimationContinuation {
    One([u8; 20]),
    Two([u8; 40]),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SerialAnimationStep {
    pub from_appearance: u32,
    pub to_appearance: u32,
    pub duration: f32,
    pub loop_count: u32,
    /// Four bytes not yet named by the differential.
    pub trailer: [u8; 4],
}

impl SerialAnimationContinuation {
    /// Construct the complete capture-backed serial topology from typed
    /// steps. BYOND 516.1687 has emitted exactly one or two continuation
    /// records; other counts are rejected rather than silently truncated.
    pub fn try_from_steps(steps: &[SerialAnimationStep]) -> Result<Self, DecodeError> {
        fn encode(step: SerialAnimationStep, out: &mut [u8]) -> Result<(), DecodeError> {
            if !step.duration.is_finite() || step.duration < 0.0 {
                return Err(DecodeError::InvalidInitializationPacket);
            }
            out[..4].copy_from_slice(&step.from_appearance.to_le_bytes());
            out[4..8].copy_from_slice(&step.to_appearance.to_le_bytes());
            out[8..12].copy_from_slice(&step.duration.to_le_bytes());
            out[12..16].copy_from_slice(&step.loop_count.to_le_bytes());
            out[16..20].copy_from_slice(&step.trailer);
            Ok(())
        }

        match steps {
            [step] => {
                let mut raw = [0; 20];
                encode(*step, &mut raw)?;
                Ok(Self::One(raw))
            }
            [first, second] => {
                let mut raw = [0; 40];
                encode(*first, &mut raw[..20])?;
                encode(*second, &mut raw[20..])?;
                Ok(Self::Two(raw))
            }
            _ => Err(DecodeError::InvalidInitializationPacket),
        }
    }

    pub fn steps(self) -> Vec<SerialAnimationStep> {
        let raw: &[u8] = match &self {
            Self::One(raw) => raw,
            Self::Two(raw) => raw,
        };
        raw.chunks_exact(20)
            .map(|step| SerialAnimationStep {
                from_appearance: u32::from_le_bytes(step[..4].try_into().expect("chunk")),
                to_appearance: u32::from_le_bytes(step[4..8].try_into().expect("chunk")),
                duration: f32::from_le_bytes(step[8..12].try_into().expect("chunk")),
                loop_count: u32::from_le_bytes(step[12..16].try_into().expect("chunk")),
                trailer: step[16..20].try_into().expect("chunk"),
            })
            .collect()
    }

    pub const fn step_count(self) -> u8 {
        match self {
            Self::One(_) => 1,
            Self::Two(_) => 2,
        }
    }
}

pub const ANIMATION_FLAG_END_NOW: u8 = 0x01;
pub const ANIMATION_FLAG_LINEAR_TRANSFORM: u8 = 0x02;
pub const ANIMATION_FLAG_PARALLEL: u8 = 0x04;
pub const ANIMATION_FLAG_SLICE: u8 = 0x08;
pub const ANIMATION_FLAG_END_LOOP: u8 = 0x10;
/// Target DM language constants which exceed the only observed wire flag byte.
/// They are not truncated or claimed as `0x00f0` wire bits.
pub const DM_ANIMATION_RELATIVE: u16 = 0x0100;
pub const DM_ANIMATION_CONTINUE: u16 = 0x0200;
pub const ANIMATION_EASE_IN: u8 = 0x40;
pub const ANIMATION_EASE_OUT: u8 = 0x80;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AnimationFlags(pub u8);

/// Provenance split for the target's one-byte animation flag field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AnimationFlagEvidence {
    /// Bits independently exercised in retained 516.1687 traffic.
    pub capture_proven: u8,
    /// Named target DM constants that fit the byte, but lack an isolated wire
    /// differential in the retained corpus.
    pub language_named: u8,
    pub unknown: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnimationFlagProjectionError {
    /// RELATIVE and/or CONTINUE alter the serial continuation topology and
    /// therefore require prior/next step context; they are not flag-byte bits.
    RequiresSerialContinuationContext(u16),
    UnknownHighBits(u16),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnimationExtendedControl {
    Relative,
    Continue,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnimationExtendedControlWireMapping {
    /// The control changes the 58/78-byte serial continuation topology. It is
    /// never truncated into the one-byte wire flags field.
    SerialContinuationTopology,
}

impl AnimationExtendedControl {
    pub const fn dm_value(self) -> u16 {
        match self {
            Self::Relative => DM_ANIMATION_RELATIVE,
            Self::Continue => DM_ANIMATION_CONTINUE,
        }
    }

    pub const fn wire_mapping(self) -> AnimationExtendedControlWireMapping {
        AnimationExtendedControlWireMapping::SerialContinuationTopology
    }
}

impl AnimationFlags {
    pub const KNOWN_MASK: u8 = ANIMATION_FLAG_END_NOW
        | ANIMATION_FLAG_LINEAR_TRANSFORM
        | ANIMATION_FLAG_PARALLEL
        | ANIMATION_FLAG_SLICE
        | ANIMATION_FLAG_END_LOOP;

    pub const fn end_now(self) -> bool {
        self.0 & ANIMATION_FLAG_END_NOW != 0
    }
    pub const fn linear_transform(self) -> bool {
        self.0 & ANIMATION_FLAG_LINEAR_TRANSFORM != 0
    }
    pub const fn parallel(self) -> bool {
        self.0 & ANIMATION_FLAG_PARALLEL != 0
    }
    pub const fn slice(self) -> bool {
        self.0 & ANIMATION_FLAG_SLICE != 0
    }
    pub const fn end_loop(self) -> bool {
        self.0 & ANIMATION_FLAG_END_LOOP != 0
    }
    pub const fn unknown_bits(self) -> u8 {
        self.0 & !Self::KNOWN_MASK
    }

    pub const fn evidence(self) -> AnimationFlagEvidence {
        const CAPTURE_PROVEN: u8 = ANIMATION_FLAG_END_NOW | ANIMATION_FLAG_PARALLEL;
        const LANGUAGE_ONLY: u8 =
            ANIMATION_FLAG_LINEAR_TRANSFORM | ANIMATION_FLAG_SLICE | ANIMATION_FLAG_END_LOOP;
        AnimationFlagEvidence {
            capture_proven: self.0 & CAPTURE_PROVEN,
            language_named: self.0 & LANGUAGE_ONLY,
            unknown: self.0 & !(CAPTURE_PROVEN | LANGUAGE_ONLY),
        }
    }

    /// Project target DM flags into the only demonstrated wire flag byte.
    /// High controls are rejected explicitly instead of being truncated.
    pub const fn try_from_dm_flags(flags: u16) -> Result<Self, AnimationFlagProjectionError> {
        let extended = flags & (DM_ANIMATION_RELATIVE | DM_ANIMATION_CONTINUE);
        if extended != 0 {
            return Err(AnimationFlagProjectionError::RequiresSerialContinuationContext(extended));
        }
        let other_high = flags & 0xff00;
        if other_high != 0 {
            return Err(AnimationFlagProjectionError::UnknownHighBits(other_high));
        }
        Ok(Self(flags as u8))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AnimationEasing(pub u8);

/// Low-six-bit `animate()` easing modes defined by the target DM language.
/// Unknown values remain lossless through [`AnimationEasingMode::Unknown`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnimationEasingMode {
    Linear,
    Sine,
    Circular,
    Cubic,
    Bounce,
    Elastic,
    Back,
    Quadratic,
    Jump,
    Unknown(u8),
}

impl AnimationEasing {
    pub const fn ease_in(self) -> bool {
        self.0 & ANIMATION_EASE_IN != 0
    }
    pub const fn ease_out(self) -> bool {
        self.0 & ANIMATION_EASE_OUT != 0
    }
    pub const fn base_mode(self) -> u8 {
        self.0 & 0x3f
    }

    pub const fn mode(self) -> AnimationEasingMode {
        match self.base_mode() {
            0 => AnimationEasingMode::Linear,
            1 => AnimationEasingMode::Sine,
            2 => AnimationEasingMode::Circular,
            3 => AnimationEasingMode::Cubic,
            4 => AnimationEasingMode::Bounce,
            5 => AnimationEasingMode::Elastic,
            6 => AnimationEasingMode::Back,
            7 => AnimationEasingMode::Quadratic,
            8 => AnimationEasingMode::Jump,
            value => AnimationEasingMode::Unknown(value),
        }
    }
}

pub fn decode_animation_update(payload: &[u8]) -> Result<AnimationUpdate, DecodeError> {
    if !matches!(payload.len(), 14 | 38 | 58 | 66 | 78) || payload[0] != 2 {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    let reference = u16::from_le_bytes([payload[5], payload[6]]);
    let active = payload[12] != 0;
    if !active {
        if payload.len() != 14 {
            return Err(DecodeError::InvalidInitializationPacket);
        }
        return Ok(AnimationUpdate {
            fixed_header: payload[..14].try_into().expect("length checked"),
            reference,
            active,
            from_appearance: None,
            to_appearance: None,
            duration: None,
            loop_count: None,
            easing: None,
            flags: None,
            sequence: None,
            active_trailer: None,
            parallel_continuation: None,
            serial_continuation: None,
        });
    }
    if !matches!(payload.len(), 38 | 58 | 66 | 78) {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    Ok(AnimationUpdate {
        fixed_header: payload[..14].try_into().expect("length checked"),
        reference,
        active,
        from_appearance: Some(u32::from_le_bytes(
            payload[14..18].try_into().expect("length checked"),
        )),
        to_appearance: Some(u32::from_le_bytes(
            payload[18..22].try_into().expect("length checked"),
        )),
        duration: Some(f32::from_le_bytes(
            payload[22..26].try_into().expect("length checked"),
        )),
        loop_count: Some(u32::from_le_bytes(
            payload[26..30].try_into().expect("length checked"),
        )),
        easing: Some(payload[30]),
        flags: Some(payload[31]),
        sequence: Some(u32::from_le_bytes(
            payload[32..36].try_into().expect("length checked"),
        )),
        active_trailer: Some(payload[36..38].try_into().expect("length checked")),
        parallel_continuation: (payload.len() == 66)
            .then(|| payload[38..66].try_into().expect("length checked")),
        serial_continuation: match payload.len() {
            58 => Some(SerialAnimationContinuation::One(
                payload[38..58].try_into().expect("length checked"),
            )),
            78 => Some(SerialAnimationContinuation::Two(
                payload[38..78].try_into().expect("length checked"),
            )),
            _ => None,
        },
    })
}

/// Losslessly encode either observed 14-byte completion or 38-byte active
/// animation form. The typed projection must agree with the retained header.
pub fn encode_animation_update_payload(value: AnimationUpdate) -> Result<Vec<u8>, DecodeError> {
    if value.fixed_header[0] != 2
        || u16::from_le_bytes([value.fixed_header[5], value.fixed_header[6]]) != value.reference
        || (value.fixed_header[12] != 0) != value.active
    {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    let mut out = value.fixed_header.to_vec();
    if !value.active {
        if value.from_appearance.is_some()
            || value.to_appearance.is_some()
            || value.duration.is_some()
            || value.loop_count.is_some()
            || value.easing.is_some()
            || value.flags.is_some()
            || value.sequence.is_some()
            || value.active_trailer.is_some()
            || value.parallel_continuation.is_some()
            || value.serial_continuation.is_some()
        {
            return Err(DecodeError::InvalidInitializationPacket);
        }
        return Ok(out);
    }
    let (
        Some(from),
        Some(to),
        Some(duration),
        Some(loops),
        Some(easing),
        Some(flags),
        Some(sequence),
        Some(trailer),
    ) = (
        value.from_appearance,
        value.to_appearance,
        value.duration,
        value.loop_count,
        value.easing,
        value.flags,
        value.sequence,
        value.active_trailer,
    )
    else {
        return Err(DecodeError::InvalidInitializationPacket);
    };
    out.extend_from_slice(&from.to_le_bytes());
    out.extend_from_slice(&to.to_le_bytes());
    out.extend_from_slice(&duration.to_le_bytes());
    out.extend_from_slice(&loops.to_le_bytes());
    out.push(easing);
    out.push(flags);
    out.extend_from_slice(&sequence.to_le_bytes());
    out.extend_from_slice(&trailer);
    if let Some(continuation) = value.parallel_continuation {
        out.extend_from_slice(&continuation);
    }
    if let Some(continuation) = value.serial_continuation {
        match continuation {
            SerialAnimationContinuation::One(raw) => out.extend_from_slice(&raw),
            SerialAnimationContinuation::Two(raw) => out.extend_from_slice(&raw),
        }
    }
    if value.parallel_continuation.is_some() && value.serial_continuation.is_some() {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    Ok(out)
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ParallelAnimationContinuation {
    pub from_appearance: u32,
    pub to_appearance: u32,
    pub duration: f32,
    pub loop_count: u32,
    pub easing: u8,
    pub flags: u8,
    pub sequence: u32,
    pub chain_index: u32,
    pub reserved: u16,
}

impl ParallelAnimationContinuation {
    /// Validate the invariants demonstrated by the 66-byte parallel form.
    /// Unknown easing base modes and non-parallel flag bits remain lossless.
    pub const fn is_valid(self) -> bool {
        self.duration.is_finite()
            && self.duration >= 0.0
            && AnimationFlags(self.flags).parallel()
            && self.chain_index != 0
            && self.reserved == 0
    }
}

/// Decodes the additional 28-byte step observed when `ANIMATION_PARALLEL`
/// appends a second transition to an active animation packet.
pub fn decode_parallel_animation_continuation(
    payload: &[u8],
) -> Result<ParallelAnimationContinuation, DecodeError> {
    if payload.len() != 66 || payload[0] != 2 || payload[12] == 0 {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    let step = &payload[38..];
    Ok(ParallelAnimationContinuation {
        from_appearance: u32::from_le_bytes(step[..4].try_into().expect("length checked")),
        to_appearance: u32::from_le_bytes(step[4..8].try_into().expect("length checked")),
        duration: f32::from_le_bytes(step[8..12].try_into().expect("length checked")),
        loop_count: u32::from_le_bytes(step[12..16].try_into().expect("length checked")),
        easing: step[16],
        flags: step[17],
        sequence: u32::from_le_bytes(step[18..22].try_into().expect("length checked")),
        chain_index: u32::from_le_bytes(step[22..26].try_into().expect("length checked")),
        reserved: u16::from_le_bytes(step[26..28].try_into().expect("length checked")),
    })
}

/// Append the exact observed 28-byte `ANIMATION_PARALLEL` continuation to an
/// active animation envelope.
pub fn encode_parallel_animation_payload(
    value: AnimationUpdate,
    continuation: ParallelAnimationContinuation,
) -> Result<Vec<u8>, DecodeError> {
    if !continuation.is_valid() {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    let mut out = encode_animation_update_payload(value)?;
    if out.len() != 38 {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    out.extend_from_slice(&continuation.from_appearance.to_le_bytes());
    out.extend_from_slice(&continuation.to_appearance.to_le_bytes());
    out.extend_from_slice(&continuation.duration.to_le_bytes());
    out.extend_from_slice(&continuation.loop_count.to_le_bytes());
    out.push(continuation.easing);
    out.push(continuation.flags);
    out.extend_from_slice(&continuation.sequence.to_le_bytes());
    out.extend_from_slice(&continuation.chain_index.to_le_bytes());
    out.extend_from_slice(&continuation.reserved.to_le_bytes());
    Ok(out)
}

/// Server-issued input prompt; one nullable text form is capture-backed.
pub const SERVER_PROMPT_TYPE: u16 = 0x0062;
pub const SERVER_ALERT_TYPE: u16 = 0x0092;

/// The two independently consumed millisecond intervals carried by `0x0037`.
/// The optional runtime value falls back to the base value when absent or zero.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TickInterval {
    pub base_milliseconds: u32,
    pub runtime_milliseconds: Option<u32>,
}

impl TickInterval {
    pub const fn duplicated(milliseconds: u32) -> Self {
        Self {
            base_milliseconds: milliseconds,
            runtime_milliseconds: Some(milliseconds),
        }
    }

    pub const fn effective_milliseconds(self) -> u32 {
        match self.runtime_milliseconds {
            Some(value) if value != 0 => value,
            _ => self.base_milliseconds,
        }
    }
}

/// Decode the statically accepted four- and eight-byte `0x0037` forms.
pub fn decode_tick_interval(payload: &[u8]) -> Result<TickInterval, DecodeError> {
    if payload.len() != 4 && payload.len() != 8 {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    Ok(TickInterval {
        base_milliseconds: u32::from_le_bytes(payload[..4].try_into().expect("length checked")),
        runtime_milliseconds: (payload.len() == 8)
            .then(|| u32::from_le_bytes(payload[4..8].try_into().expect("length checked"))),
    })
}

pub fn encode_tick_interval_payload(value: TickInterval) -> Vec<u8> {
    let mut payload = Vec::with_capacity(if value.runtime_milliseconds.is_some() {
        8
    } else {
        4
    });
    payload.extend_from_slice(&value.base_milliseconds.to_le_bytes());
    if let Some(runtime) = value.runtime_milliseconds {
        payload.extend_from_slice(&runtime.to_le_bytes());
    }
    payload
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IconDimensions {
    pub width: u16,
    pub height: u16,
    pub control: IconDimensionControl,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IconDimensionControl(pub u16);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IconLayoutMode {
    HeightStride,
    WidthStrideMode1,
    WidthStrideMode2,
    Unknown(u16),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NativeIconMode {
    Enabled,
    Disabled,
}

impl IconDimensionControl {
    pub const fn native_icons(self) -> bool {
        self.0 & 0x8000 == 0
    }

    pub const fn layout_mode(self) -> u16 {
        self.0 & 0x7fff
    }

    pub const fn layout(self) -> IconLayoutMode {
        match self.layout_mode() {
            0 => IconLayoutMode::HeightStride,
            1 => IconLayoutMode::WidthStrideMode1,
            2 => IconLayoutMode::WidthStrideMode2,
            value => IconLayoutMode::Unknown(value),
        }
    }

    pub const fn native_icon_mode(self) -> NativeIconMode {
        if self.native_icons() {
            NativeIconMode::Enabled
        } else {
            NativeIconMode::Disabled
        }
    }

    pub const fn from_parts(layout: IconLayoutMode, native_icons: NativeIconMode) -> Option<Self> {
        let layout = match layout {
            IconLayoutMode::HeightStride => 0,
            IconLayoutMode::WidthStrideMode1 => 1,
            IconLayoutMode::WidthStrideMode2 => 2,
            IconLayoutMode::Unknown(value) if value > 2 && value <= 0x7fff => value,
            IconLayoutMode::Unknown(_) => return None,
        };
        Some(Self(
            layout
                | match native_icons {
                    NativeIconMode::Enabled => 0,
                    NativeIconMode::Disabled => 0x8000,
                },
        ))
    }
}

/// Decode `0x00c8`. Default and `world.icon_size=64` fixtures emitted
/// 32×32 and 64×64 respectively, followed by a control word.
pub fn decode_icon_dimensions(payload: &[u8]) -> Result<IconDimensions, DecodeError> {
    if payload.len() != 6 {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    Ok(IconDimensions {
        width: u16::from_le_bytes(payload[..2].try_into().expect("length checked")),
        height: u16::from_le_bytes(payload[2..4].try_into().expect("length checked")),
        control: IconDimensionControl(u16::from_le_bytes(
            payload[4..6].try_into().expect("length checked"),
        )),
    })
}

pub fn encode_icon_dimensions_payload(value: IconDimensions) -> [u8; 6] {
    let width = value.width.to_le_bytes();
    let height = value.height.to_le_bytes();
    let control = value.control.0.to_le_bytes();
    [
        width[0], width[1], height[0], height[1], control[0], control[1],
    ]
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ServerTextPrompt<'a> {
    pub title: &'a [u8],
    pub default_value: &'a [u8],
    pub help: &'a [u8],
    pub input_flags: u32,
    pub descriptor_flags: u16,
    pub prompt_id: u32,
}

/// Decode the exact three-string plus ten-byte-tail form emitted by the
/// controlled 516.1687 nullable-text `input()` fixture.
pub fn decode_server_text_prompt(payload: &[u8]) -> Result<ServerTextPrompt<'_>, DecodeError> {
    fn take_nul(input: &[u8]) -> Option<(&[u8], &[u8])> {
        let end = input.iter().position(|byte| *byte == 0)?;
        Some((&input[..end], &input[end + 1..]))
    }

    let (title, rest) = take_nul(payload).ok_or(DecodeError::InvalidInitializationPacket)?;
    let (default_value, rest) = take_nul(rest).ok_or(DecodeError::InvalidInitializationPacket)?;
    let (help, tail) = take_nul(rest).ok_or(DecodeError::InvalidInitializationPacket)?;
    if tail.len() != 10 {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    Ok(ServerTextPrompt {
        title,
        default_value,
        help,
        input_flags: u32::from_le_bytes(tail[..4].try_into().expect("length checked")),
        descriptor_flags: u16::from_le_bytes(tail[4..6].try_into().expect("length checked")),
        prompt_id: u32::from_le_bytes(tail[6..].try_into().expect("length checked")),
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerAlert<'a> {
    pub prompt_id: u32,
    pub help: &'a [u8],
    pub title: &'a [u8],
    pub buttons: Vec<&'a [u8]>,
}

pub fn decode_server_alert(payload: &[u8]) -> Result<ServerAlert<'_>, DecodeError> {
    fn take_nul(input: &[u8]) -> Option<(&[u8], &[u8])> {
        let end = input.iter().position(|byte| *byte == 0)?;
        Some((&input[..end], &input[end + 1..]))
    }

    if payload.len() < 6 {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    let prompt_id = u32::from_le_bytes(payload[..4].try_into().expect("length checked"));
    let (help, rest) = take_nul(&payload[4..]).ok_or(DecodeError::InvalidInitializationPacket)?;
    let (title, rest) = take_nul(rest).ok_or(DecodeError::InvalidInitializationPacket)?;
    if rest.len() < 2 {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    let count = usize::from(u16::from_le_bytes([rest[0], rest[1]]));
    let mut rest = &rest[2..];
    // Every button consumes at least its NUL terminator. Reject impossible
    // counts before reserving attacker-controlled capacity.
    if count > 3 || count > rest.len() {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    let mut buttons = Vec::with_capacity(count);
    for _ in 0..count {
        let (button, tail) = take_nul(rest).ok_or(DecodeError::InvalidInitializationPacket)?;
        buttons.push(button);
        rest = tail;
    }
    if !rest.is_empty() {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    Ok(ServerAlert {
        prompt_id,
        help,
        title,
        buttons,
    })
}

/// The NUL-terminated Topic text carried by interactive client `0x0081`.
///
/// A headless 516.1687 differential sent `?foo=bar\0`; the stock server
/// invoked `client.Topic()` with `foo=bar`. Bytes are retained instead of
/// assuming UTF-8 because BYOND's legacy client strings are byte-oriented.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClientTopicRequest<'a> {
    pub topic: &'a [u8],
}

pub fn decode_client_topic_request(payload: &[u8]) -> Result<ClientTopicRequest<'_>, DecodeError> {
    let Some((&0, topic)) = payload.split_last() else {
        return Err(DecodeError::InvalidInitializationPacket);
    };
    if topic.contains(&0) {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    Ok(ClientTopicRequest { topic })
}

pub fn encode_client_topic_request_payload(topic: &[u8]) -> Result<Vec<u8>, DecodeError> {
    if topic.contains(&0) {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    let mut payload = Vec::with_capacity(topic.len() + 1);
    payload.extend_from_slice(topic);
    payload.push(0);
    Ok(payload)
}

/// Quit payload shapes documented or observed for 516-family clients.
///
/// 516.1687 accepts empty, NUL, and non-NUL payload variants identically.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClientQuit {
    Empty,
    NullTerminated,
    Opaque,
}

pub fn decode_client_quit(payload: &[u8]) -> Result<ClientQuit, DecodeError> {
    match payload {
        [] => Ok(ClientQuit::Empty),
        [0] => Ok(ClientQuit::NullTerminated),
        _ => Ok(ClientQuit::Opaque),
    }
}

/// Nine-byte packet observed immediately after appearance id 5 is described.
/// Repetition of the exact packet later supports the assignment interpretation,
/// while the trailing byte remains opaque.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AppearanceAssignment {
    pub target: AppearanceAssignmentTarget,
    pub appearance_id: u32,
    /// Present on the wire, but not consumed by the pinned receiver handler.
    pub reserved: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AppearanceAssignmentTarget {
    /// Atom-table index zero, occupied by the connection's own mob in every
    /// retained login.
    ClientMob,
    /// A nonzero index in the receiver's client-side atom table.
    AtomTableIndex(u32),
}

impl AppearanceAssignment {
    /// The pinned receiver passes the full wire word to its atom-table helper,
    /// whose appearance comparison and storage read only the low 16 bits.
    pub const fn effective_appearance_id(self) -> u16 {
        self.appearance_id as u16
    }
}

pub fn decode_appearance_assignment(payload: &[u8]) -> Result<AppearanceAssignment, DecodeError> {
    if payload.len() != 9 {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    let atom_id = u32::from_le_bytes(payload[..4].try_into().expect("length checked"));
    Ok(AppearanceAssignment {
        target: if atom_id == 0 {
            AppearanceAssignmentTarget::ClientMob
        } else {
            AppearanceAssignmentTarget::AtomTableIndex(atom_id)
        },
        appearance_id: u32::from_le_bytes(payload[4..8].try_into().expect("length checked")),
        reserved: payload[8],
    })
}

pub fn encode_appearance_assignment_payload(value: AppearanceAssignment) -> Vec<u8> {
    let mut payload = Vec::with_capacity(9);
    let atom_id = match value.target {
        AppearanceAssignmentTarget::ClientMob => 0,
        AppearanceAssignmentTarget::AtomTableIndex(value) => value,
    };
    payload.extend_from_slice(&atom_id.to_le_bytes());
    payload.extend_from_slice(&value.appearance_id.to_le_bytes());
    payload.push(value.reserved);
    payload
}

/// Fully bounded semantic envelope of a 516.1687 `0x0026` appearance.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AppearanceDescription<'a> {
    pub appearance_id: u32,
    pub name: &'a str,
    pub description: &'a str,
    pub icon_resource_index: u32,
    pub icon_state: &'a str,
    pub core_data: &'a [u8],
}

pub fn decode_appearance_description(
    payload: &[u8],
) -> Result<AppearanceDescription<'_>, DecodeError> {
    let sections = decode_appearance_icon_sections(payload)?;
    decode_appearance_core(sections.core_data)?;
    Ok(AppearanceDescription {
        appearance_id: sections.appearance_id,
        name: sections.name,
        description: sections.description,
        icon_resource_index: sections.icon_resource_index,
        icon_state: sections.icon_state,
        core_data: sections.core_data,
    })
}

pub fn encode_appearance_description_payload(
    value: AppearanceDescription<'_>,
) -> Result<Vec<u8>, DecodeError> {
    if value.name.as_bytes().contains(&0)
        || value.description.as_bytes().contains(&0)
        || value.icon_state.as_bytes().contains(&0)
    {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    decode_appearance_core(value.core_data)?;
    let mut payload = Vec::new();
    payload.extend_from_slice(&value.appearance_id.to_le_bytes());
    payload.extend_from_slice(value.name.as_bytes());
    payload.push(0);
    payload.extend_from_slice(value.description.as_bytes());
    payload.push(0);
    payload.extend_from_slice(&value.icon_resource_index.to_le_bytes());
    payload.extend_from_slice(value.icon_state.as_bytes());
    payload.push(0);
    payload.extend_from_slice(value.core_data);
    Ok(payload)
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AppearanceCore<'a> {
    pub discriminator: u8,
    pub icon_width: u16,
    pub icon_height: u16,
    pub direction: u8,
    pub raw_flags: u32,
    pub layer: f32,
    pub optional_data: &'a [u8],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AppearanceIconSections<'a> {
    pub appearance_id: u32,
    pub name: &'a str,
    pub description: &'a str,
    /// Zero-based resource-table index, or `0xffff` when no icon is present.
    pub icon_resource_index: u32,
    pub icon_state: &'a str,
    pub core_data: &'a [u8],
}

pub fn decode_appearance_icon_sections(
    payload: &[u8],
) -> Result<AppearanceIconSections<'_>, DecodeError> {
    if payload.len() < 10 {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    let name_end = payload[4..]
        .iter()
        .position(|&b| b == 0)
        .map(|n| n + 4)
        .ok_or(DecodeError::InvalidInitializationPacket)?;
    let description_start = name_end + 1;
    let description_end = payload[description_start..]
        .iter()
        .position(|&b| b == 0)
        .map(|n| n + description_start)
        .ok_or(DecodeError::InvalidInitializationPacket)?;
    let resource_start = description_end + 1;
    if payload.len() < resource_start + 5 {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    let state_start = resource_start + 4;
    let state_end = payload[state_start..]
        .iter()
        .position(|&b| b == 0)
        .map(|n| n + state_start)
        .ok_or(DecodeError::InvalidInitializationPacket)?;
    Ok(AppearanceIconSections {
        appearance_id: u32::from_le_bytes(payload[..4].try_into().expect("length checked")),
        name: std::str::from_utf8(&payload[4..name_end])
            .map_err(|_| DecodeError::InvalidInitializationPacket)?,
        description: std::str::from_utf8(&payload[description_start..description_end])
            .map_err(|_| DecodeError::InvalidInitializationPacket)?,
        icon_resource_index: u32::from_le_bytes(
            payload[resource_start..state_start]
                .try_into()
                .expect("fixed length"),
        ),
        icon_state: std::str::from_utf8(&payload[state_start..state_end])
            .map_err(|_| DecodeError::InvalidInitializationPacket)?,
        core_data: &payload[state_end + 1..],
    })
}

pub fn decode_appearance_core(data: &[u8]) -> Result<AppearanceCore<'_>, DecodeError> {
    let (layer_offset, mask_offset, mask_len) = locate_appearance_core_tail(data)?;
    let optional_start = mask_offset + mask_len;
    let optional_data = data
        .get(optional_start..)
        .ok_or(DecodeError::InvalidInitializationPacket)?;
    // Validate every optional record and require exact exhaustion.
    crate::world::decode_appearance_optional_fields_at(data, mask_offset)?;
    if data.len() < 16 {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    Ok(AppearanceCore {
        discriminator: data[0],
        icon_width: u16::from_le_bytes([data[3], data[4]]),
        icon_height: u16::from_le_bytes([data[5], data[6]]),
        direction: data[11],
        raw_flags: u32::from_le_bytes(data[12..16].try_into().expect("length checked")),
        layer: f32::from_le_bytes(
            data[layer_offset..layer_offset + 4]
                .try_into()
                .expect("length checked"),
        ),
        optional_data,
    })
}

pub(crate) fn locate_appearance_core_tail(
    data: &[u8],
) -> Result<(usize, usize, usize), DecodeError> {
    // Ordinary icon appearances use the receiver-proven fixed mask offset.
    // Prefer it when its complete suffix validates; scanning for a rightmost
    // syntactic mask is ambiguous when optional numeric fields contain zeroes.
    if data.get(33) == Some(&0)
        && data.get(34).is_some()
        && crate::world::decode_appearance_optional_fields_at(data, 34).is_ok()
    {
        let mask_len = if data[34] & 0x80 == 0 { 1 } else { 4 };
        return Ok((29, 34, mask_len));
    }
    let mut found = None;
    for mask_offset in 29..data.len() {
        if data.get(mask_offset - 1) != Some(&0) {
            continue;
        }
        if crate::world::decode_appearance_optional_fields_at(data, mask_offset).is_ok() {
            let mask_len = if data[mask_offset] & 0x80 == 0 { 1 } else { 4 };
            let layer_offset = mask_offset
                .checked_sub(5)
                .ok_or(DecodeError::InvalidInitializationPacket)?;
            // Earlier zero bytes can form syntactically valid empty masks.
            // The real mask is the rightmost candidate whose grammar consumes
            // the complete suffix.
            found = Some((layer_offset, mask_offset, mask_len));
        }
    }
    found.ok_or(DecodeError::InvalidInitializationPacket)
}

pub fn decode_icon_appearance_optional_mask(core_data: &[u8]) -> Result<u32, DecodeError> {
    let mask_offset = 34;
    if core_data.len() <= mask_offset {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    let low = core_data[mask_offset];
    if low & 0x80 == 0 {
        Ok(u32::from(low))
    } else if core_data.len() >= mask_offset + 4 {
        Ok(u32::from_le_bytes(
            core_data[mask_offset..mask_offset + 4]
                .try_into()
                .expect("length checked"),
        ))
    } else {
        Err(DecodeError::InvalidInitializationPacket)
    }
}

pub fn decode_icon_transform(core_data: &[u8]) -> Result<[f32; 6], DecodeError> {
    let mask = decode_icon_appearance_optional_mask(core_data)?;
    let mask_offset = 34;
    let mask_len = if core_data[mask_offset] & 0x80 == 0 {
        1
    } else {
        4
    };
    let start = mask_offset + mask_len;
    if mask & 0x20 == 0 || core_data.len() < start + 24 {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    let mut values = [0.0; 6];
    for (index, value) in values.iter_mut().enumerate() {
        let offset = start + index * 4;
        *value = f32::from_le_bytes(
            core_data[offset..offset + 4]
                .try_into()
                .expect("length checked"),
        );
    }
    Ok(values)
}

pub fn decode_icon_overlay_ids(core_data: &[u8]) -> Result<Vec<u32>, DecodeError> {
    if core_data.len() < 39 {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    let count = u16::from_le_bytes([core_data[25], core_data[26]]) as usize;
    if count == 0 || core_data.len() != 35 + count * 4 {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    Ok(core_data[27..27 + count * 4]
        .chunks_exact(4)
        .map(|b| u32::from_le_bytes(b.try_into().expect("chunk")))
        .collect())
}

pub fn decode_icon_underlay_ids(core_data: &[u8]) -> Result<Vec<u32>, DecodeError> {
    if core_data.len() < 39 || core_data[25..27] != [0, 0] {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    let count = u16::from_le_bytes([core_data[27], core_data[28]]) as usize;
    if count == 0 || core_data.len() != 35 + count * 4 {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    Ok(core_data[29..29 + count * 4]
        .chunks_exact(4)
        .map(|b| u32::from_le_bytes(b.try_into().expect("chunk")))
        .collect())
}

pub fn decode_icon_screen_loc(core_data: &[u8]) -> Result<&str, DecodeError> {
    if core_data.len() < 35 {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    let end = core_data[33..]
        .iter()
        .position(|&byte| byte == 0)
        .map(|offset| offset + 33)
        .ok_or(DecodeError::InvalidInitializationPacket)?;
    std::str::from_utf8(&core_data[33..end]).map_err(|_| DecodeError::InvalidInitializationPacket)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AppearanceFilterHeader<'a> {
    pub raw_mask: u32,
    pub count: u8,
    pub first_type: u8,
    pub records: &'a [u8],
}

/// One filter record using the generic 516.1687 filter parameter-mask grammar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppearanceFilterWireRecord<'a> {
    pub filter_type: u8,
    /// Versioned common prefix: alpha byte followed by a `u32le` identity.
    pub common: &'a [u8],
    /// The extension marker (`0x80`) is removed, matching the pinned client.
    pub parameter_mask: u32,
    pub parameters: &'a [u8],
    pub encoded: &'a [u8],
}

/// Filter type identifiers proven by retained 516.1687 records and the pinned
/// receiver. Other identifiers remain lossless because their public/wire
/// mapping has not been established for the target build.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppearanceFilterType {
    Blur,
    Outline,
    DropShadow,
    Layer,
    Wave,
    Ripple,
    Alpha,
    Displacement,
    ColorMatrix,
    RadialBlur,
    AngularBlur,
    Rays,
    GaussianBlur,
    Bloom,
    Unknown(u8),
}

impl AppearanceFilterWireRecord<'_> {
    pub const fn alpha(&self) -> Option<u8> {
        self.common.first().copied()
    }

    pub fn identity(&self) -> Option<u32> {
        self.common
            .get(1..5)
            .and_then(|bytes| <[u8; 4]>::try_from(bytes).ok())
            .map(u32::from_le_bytes)
    }

    pub const fn filter_kind(&self) -> AppearanceFilterType {
        match self.filter_type {
            1 => AppearanceFilterType::Blur,
            2 => AppearanceFilterType::Outline,
            3 => AppearanceFilterType::DropShadow,
            4 => AppearanceFilterType::Layer,
            5 => AppearanceFilterType::Wave,
            6 => AppearanceFilterType::Ripple,
            7 => AppearanceFilterType::Alpha,
            8 => AppearanceFilterType::Displacement,
            9 => AppearanceFilterType::ColorMatrix,
            10 => AppearanceFilterType::RadialBlur,
            11 => AppearanceFilterType::AngularBlur,
            12 => AppearanceFilterType::Rays,
            13 => AppearanceFilterType::GaussianBlur,
            14 => AppearanceFilterType::Bloom,
            value => AppearanceFilterType::Unknown(value),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppearanceFilterSequence<'a> {
    pub count: u8,
    pub records: Vec<AppearanceFilterWireRecord<'a>>,
    pub encoded: &'a [u8],
}

/// Parameter bits whose field lengths are proven in the pinned receiver.
/// Bit `0x80` is the extended-mask marker and is not a parameter.
pub const APPEARANCE_FILTER_PARAMETER_MASK_516_1687: u32 = 0x7f7f;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppearanceFilterParameterWireType {
    U32Le,
    U16Le,
    NulTerminatedBytes,
    TwentyU32Le,
    U8,
    OptionalSixU32Le,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AppearanceFilterParameterDescriptor {
    pub bit: u32,
    pub wire_type: AppearanceFilterParameterWireType,
    pub semantic: AppearanceFilterParameterSemantic,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppearanceFilterParameterSemantic {
    Size,
    Color,
    X,
    Y,
    Offset,
    Flags,
    Repeat,
    Icon,
    RenderSource,
    ColorMatrix,
    Falloff,
    Radius,
    Space,
    Transform,
}

/// Complete statically traced generic `FilterBase` parameter layout.
pub const APPEARANCE_FILTER_PARAMETER_LAYOUT_516_1687: &[AppearanceFilterParameterDescriptor] = &[
    AppearanceFilterParameterDescriptor {
        bit: 0x0001,
        wire_type: AppearanceFilterParameterWireType::U32Le,
        semantic: AppearanceFilterParameterSemantic::Size,
    },
    AppearanceFilterParameterDescriptor {
        bit: 0x0002,
        wire_type: AppearanceFilterParameterWireType::U32Le,
        semantic: AppearanceFilterParameterSemantic::Color,
    },
    AppearanceFilterParameterDescriptor {
        bit: 0x0004,
        wire_type: AppearanceFilterParameterWireType::U32Le,
        semantic: AppearanceFilterParameterSemantic::X,
    },
    AppearanceFilterParameterDescriptor {
        bit: 0x0008,
        wire_type: AppearanceFilterParameterWireType::U32Le,
        semantic: AppearanceFilterParameterSemantic::Y,
    },
    AppearanceFilterParameterDescriptor {
        bit: 0x0010,
        wire_type: AppearanceFilterParameterWireType::U32Le,
        semantic: AppearanceFilterParameterSemantic::Offset,
    },
    AppearanceFilterParameterDescriptor {
        bit: 0x0020,
        wire_type: AppearanceFilterParameterWireType::U16Le,
        semantic: AppearanceFilterParameterSemantic::Flags,
    },
    AppearanceFilterParameterDescriptor {
        bit: 0x0040,
        wire_type: AppearanceFilterParameterWireType::U32Le,
        semantic: AppearanceFilterParameterSemantic::Repeat,
    },
    AppearanceFilterParameterDescriptor {
        bit: 0x0100,
        wire_type: AppearanceFilterParameterWireType::U32Le,
        semantic: AppearanceFilterParameterSemantic::Icon,
    },
    AppearanceFilterParameterDescriptor {
        bit: 0x0200,
        wire_type: AppearanceFilterParameterWireType::NulTerminatedBytes,
        semantic: AppearanceFilterParameterSemantic::RenderSource,
    },
    AppearanceFilterParameterDescriptor {
        bit: 0x0400,
        wire_type: AppearanceFilterParameterWireType::TwentyU32Le,
        semantic: AppearanceFilterParameterSemantic::ColorMatrix,
    },
    AppearanceFilterParameterDescriptor {
        bit: 0x0800,
        wire_type: AppearanceFilterParameterWireType::U32Le,
        semantic: AppearanceFilterParameterSemantic::Falloff,
    },
    AppearanceFilterParameterDescriptor {
        bit: 0x1000,
        wire_type: AppearanceFilterParameterWireType::U32Le,
        semantic: AppearanceFilterParameterSemantic::Radius,
    },
    AppearanceFilterParameterDescriptor {
        bit: 0x2000,
        wire_type: AppearanceFilterParameterWireType::U8,
        semantic: AppearanceFilterParameterSemantic::Space,
    },
    AppearanceFilterParameterDescriptor {
        bit: 0x4000,
        wire_type: AppearanceFilterParameterWireType::OptionalSixU32Le,
        semantic: AppearanceFilterParameterSemantic::Transform,
    },
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppearanceFilterNumericValidation {
    ValidatedKnownTypeAndMask,
    UnresolvedTypeOrMask,
}

/// Production-safety validation for the numeric fields of exact known
/// type/mask pairs. Structural decoding remains lossless and intentionally
/// accepts non-finite words for diagnostics and future evidence.
pub fn validate_known_filter_numeric_safety(
    record: &AppearanceFilterWireRecord<'_>,
) -> Result<AppearanceFilterNumericValidation, DecodeError> {
    let producer_number_at = |offset: usize| {
        record
            .parameters
            .get(offset..offset + 4)
            .and_then(|bytes| <[u8; 4]>::try_from(bytes).ok())
            // Overflow literals are stock-producer proven to serialize as
            // infinity. NaN filter values are discarded by DreamDaemon.
            .is_some_and(|bytes| !f32::from_le_bytes(bytes).is_nan())
    };
    let valid = match (record.filter_kind(), record.parameter_mask) {
        (AppearanceFilterType::Blur, 0x0001) => producer_number_at(0),
        (AppearanceFilterType::Outline, 0x0023) => producer_number_at(0),
        (AppearanceFilterType::DropShadow, 0x001f) => {
            producer_number_at(0) && producer_number_at(8) && producer_number_at(12)
        }
        (AppearanceFilterType::Wave, 0x003d) => {
            producer_number_at(0)
                && producer_number_at(4)
                && producer_number_at(8)
                && producer_number_at(12)
        }
        (AppearanceFilterType::ColorMatrix, 0x0420) => {
            record.parameters.len() == 82 && (0..20).all(|index| producer_number_at(2 + index * 4))
        }
        _ => return Ok(AppearanceFilterNumericValidation::UnresolvedTypeOrMask),
    };
    if !valid {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    Ok(AppearanceFilterNumericValidation::ValidatedKnownTypeAndMask)
}

/// Decode the filter sequence beginning at its count byte.
///
/// The pinned client uses the same parameter mask for every filter type; the
/// type selects interpretation, not record framing. This makes later
/// appearance fields safely reachable without understanding every parameter.
pub fn decode_icon_filter_sequence(
    data: &[u8],
) -> Result<AppearanceFilterSequence<'_>, DecodeError> {
    let count = *data
        .first()
        .ok_or(DecodeError::InvalidInitializationPacket)?;
    let mut offset = 1usize;
    let mut records = Vec::with_capacity(usize::from(count));
    for _ in 0..count {
        let start = offset;
        let filter_type = *data
            .get(offset)
            .ok_or(DecodeError::InvalidInitializationPacket)?;
        offset += 1;
        let common = data
            .get(offset..offset + 5)
            .ok_or(DecodeError::InvalidInitializationPacket)?;
        offset += 5;
        let low = *data
            .get(offset)
            .ok_or(DecodeError::InvalidInitializationPacket)?;
        let parameter_mask = if low & 0x80 == 0 {
            offset += 1;
            u32::from(low)
        } else {
            let raw = u32::from_le_bytes(
                data.get(offset..offset + 4)
                    .ok_or(DecodeError::InvalidInitializationPacket)?
                    .try_into()
                    .expect("length checked"),
            );
            offset += 4;
            raw & !0x80
        };
        if parameter_mask & !APPEARANCE_FILTER_PARAMETER_MASK_516_1687 != 0 {
            return Err(DecodeError::InvalidInitializationPacket);
        }
        let parameter_start = offset;
        for (bit, len) in [
            (0x0001, 4),
            (0x0002, 4),
            (0x0004, 4),
            (0x0008, 4),
            (0x0010, 4),
            (0x0020, 2),
            (0x0040, 4),
            (0x0100, 4),
        ] {
            if parameter_mask & bit != 0 {
                offset = offset
                    .checked_add(len)
                    .ok_or(DecodeError::InvalidInitializationPacket)?;
            }
        }
        if parameter_mask & 0x0200 != 0 {
            let nul = data
                .get(offset..)
                .ok_or(DecodeError::InvalidInitializationPacket)?
                .iter()
                .position(|&byte| byte == 0)
                .ok_or(DecodeError::InvalidInitializationPacket)?;
            offset += nul + 1;
        }
        for (bit, len) in [(0x0400, 80), (0x0800, 4), (0x1000, 4), (0x2000, 1)] {
            if parameter_mask & bit != 0 {
                offset = offset
                    .checked_add(len)
                    .ok_or(DecodeError::InvalidInitializationPacket)?;
            }
        }
        if parameter_mask & 0x4000 != 0 {
            let present = *data
                .get(offset)
                .ok_or(DecodeError::InvalidInitializationPacket)?;
            offset += 1 + if present == 0 { 0 } else { 24 };
        }
        let encoded = data
            .get(start..offset)
            .ok_or(DecodeError::InvalidInitializationPacket)?;
        let parameters = data
            .get(parameter_start..offset)
            .ok_or(DecodeError::InvalidInitializationPacket)?;
        records.push(AppearanceFilterWireRecord {
            filter_type,
            common,
            parameter_mask,
            parameters,
            encoded,
        });
    }
    Ok(AppearanceFilterSequence {
        count,
        records,
        encoded: &data[..offset],
    })
}

pub fn decode_icon_filter_header(
    optional_data: &[u8],
) -> Result<AppearanceFilterHeader<'_>, DecodeError> {
    if optional_data.len() < 6 || optional_data[..4] != [0x80, 0x08, 0, 0] {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    Ok(AppearanceFilterHeader {
        raw_mask: u32::from_le_bytes(optional_data[..4].try_into().expect("length checked")),
        count: optional_data[4],
        first_type: optional_data[5],
        records: &optional_data[6..],
    })
}

pub fn encode_icon_filter_block(header: AppearanceFilterHeader<'_>) -> Vec<u8> {
    let mut encoded = Vec::with_capacity(6 + header.records.len());
    encoded.extend_from_slice(&header.raw_mask.to_le_bytes());
    encoded.push(header.count);
    encoded.push(header.first_type);
    encoded.extend_from_slice(header.records);
    encoded
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BlurFilterRecord {
    pub common: [u8; 5],
    pub parameter_mask: u8,
    pub size: f32,
}

pub fn decode_single_blur_filter(block: &[u8]) -> Result<BlurFilterRecord, DecodeError> {
    let header = decode_icon_filter_header(block)?;
    if header.count != 1
        || header.first_type != 1
        || header.records.len() != 10
        || header.records[5] != 0x01
    {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    Ok(BlurFilterRecord {
        common: header.records[..5].try_into().expect("length checked"),
        parameter_mask: header.records[5],
        size: f32::from_le_bytes(header.records[6..10].try_into().expect("length checked")),
    })
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OutlineFilterRecord {
    pub common: [u8; 5],
    pub parameter_mask: u8,
    pub size: f32,
    pub color: [u8; 3],
    pub alpha: u8,
    pub reserved: u16,
}

pub fn decode_single_outline_filter(block: &[u8]) -> Result<OutlineFilterRecord, DecodeError> {
    let header = decode_icon_filter_header(block)?;
    if header.count != 1
        || header.first_type != 2
        || header.records.len() != 16
        || header.records[5] != 0x23
    {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    Ok(OutlineFilterRecord {
        common: header.records[..5].try_into().expect("length checked"),
        parameter_mask: header.records[5],
        size: f32::from_le_bytes(header.records[6..10].try_into().expect("length checked")),
        color: header.records[10..13].try_into().expect("length checked"),
        alpha: header.records[13],
        reserved: u16::from_le_bytes(header.records[14..16].try_into().expect("length checked")),
    })
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DropShadowFilterRecord {
    pub common: [u8; 5],
    pub parameter_mask: u8,
    pub size: f32,
    pub color: [u8; 3],
    pub alpha: u8,
    pub x: f32,
    pub y: f32,
    pub trailing_word: u32,
}

fn decode_drop_shadow_record(record: &[u8]) -> Result<DropShadowFilterRecord, DecodeError> {
    if record.len() != 26 || record[5] != 0x1f {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    Ok(DropShadowFilterRecord {
        common: record[..5].try_into().expect("length checked"),
        parameter_mask: record[5],
        size: f32::from_le_bytes(record[6..10].try_into().expect("length checked")),
        color: record[10..13].try_into().expect("length checked"),
        alpha: record[13],
        x: f32::from_le_bytes(record[14..18].try_into().expect("length checked")),
        y: f32::from_le_bytes(record[18..22].try_into().expect("length checked")),
        trailing_word: u32::from_le_bytes(record[22..26].try_into().expect("length checked")),
    })
}

pub fn decode_single_drop_shadow_filter(
    block: &[u8],
) -> Result<DropShadowFilterRecord, DecodeError> {
    let header = decode_icon_filter_header(block)?;
    if header.count != 1 || header.first_type != 3 {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    decode_drop_shadow_record(header.records)
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ColorMatrixFilterRecord {
    pub common: [u8; 5],
    pub parameter_prefix: [u8; 6],
    pub matrix: [f32; 20],
}

pub fn decode_single_color_matrix_filter(
    block: &[u8],
) -> Result<ColorMatrixFilterRecord, DecodeError> {
    let header = decode_icon_filter_header(block)?;
    if header.count != 1 || header.first_type != 9 || header.records.len() != 91 {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    let sequence = decode_icon_filter_sequence(&block[4..])?;
    if sequence.encoded.len() != block.len() - 4 || sequence.records[0].parameter_mask != 0x0420 {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    let mut matrix = [0.0; 20];
    for (index, value) in matrix.iter_mut().enumerate() {
        let offset = 11 + index * 4;
        *value = f32::from_le_bytes(
            header.records[offset..offset + 4]
                .try_into()
                .expect("length checked"),
        );
    }
    Ok(ColorMatrixFilterRecord {
        common: header.records[..5].try_into().expect("length checked"),
        parameter_prefix: header.records[5..11].try_into().expect("length checked"),
        matrix,
    })
}

pub fn decode_blur_shadow_filter_pair(
    block: &[u8],
) -> Result<(BlurFilterRecord, DropShadowFilterRecord), DecodeError> {
    if block.len() != 43 || block[..6] != [0x80, 0x18, 0, 0, 2, 1] || block[16] != 3 {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    let blur = BlurFilterRecord {
        common: block[6..11].try_into().expect("length checked"),
        parameter_mask: block[11],
        size: f32::from_le_bytes(block[12..16].try_into().expect("length checked")),
    };
    Ok((blur, decode_drop_shadow_record(&block[17..43])?))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IconMaptext<'a> {
    pub text: &'a str,
    pub width: u16,
    pub height: u16,
}

pub fn decode_icon_maptext(core_data: &[u8]) -> Result<IconMaptext<'_>, DecodeError> {
    if core_data.len() < 9 || core_data[1] != 0 {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    let end = core_data[2..]
        .iter()
        .position(|&byte| byte == 0)
        .map(|offset| offset + 2)
        .ok_or(DecodeError::InvalidInitializationPacket)?;
    if end == 2 || core_data.len() < end + 5 {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    Ok(IconMaptext {
        text: std::str::from_utf8(&core_data[2..end])
            .map_err(|_| DecodeError::InvalidInitializationPacket)?,
        width: u16::from_le_bytes([core_data[end + 1], core_data[end + 2]]),
        height: u16::from_le_bytes([core_data[end + 3], core_data[end + 4]]),
    })
}

/// Conservative parse of the only captured `0x0007` world/map initialization
/// body. Names intentionally describe encoding rather than guessed semantics.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MapInitializationPrefix<'a> {
    pub little_endian_word: u16,
    pub big_endian_words: [u16; 5],
    pub opaque_body: &'a [u8],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MapWindowPrefix {
    pub left_extent: u8,
    pub right_extent: u16,
    pub lower_extent: u16,
    pub upper_extent: u16,
    pub z_level: u16,
    pub control_word: u16,
}

pub fn decode_map_window_prefix(payload: &[u8]) -> Result<MapWindowPrefix, DecodeError> {
    if payload.len() < 12 || payload[0] != 0xe7 {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    let be = |at| u16::from_be_bytes([payload[at], payload[at + 1]]);
    Ok(MapWindowPrefix {
        left_extent: payload[1],
        right_extent: be(2),
        lower_extent: be(4),
        upper_extent: be(6),
        z_level: be(8),
        control_word: be(10),
    })
}

pub fn decode_initial_mob_appearance_id(payload: &[u8]) -> Result<u32, DecodeError> {
    if payload.len() != 128 || payload[0] != 0xe7 {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    Ok(u32::from_le_bytes(
        payload[104..108].try_into().expect("length checked"),
    ))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TileAppearanceStream<'a> {
    pub header: [u8; 10],
    pub encoded_runs: &'a [u8],
}

pub fn decode_tile_appearance_stream(
    payload: &[u8],
) -> Result<TileAppearanceStream<'_>, DecodeError> {
    if payload.len() < 10 {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    Ok(TileAppearanceStream {
        header: payload[..10].try_into().expect("length checked"),
        encoded_runs: &payload[10..],
    })
}

pub fn encode_tile_appearance_stream_payload(value: TileAppearanceStream<'_>) -> Vec<u8> {
    let mut out = Vec::with_capacity(10 + value.encoded_runs.len());
    out.extend_from_slice(&value.header);
    out.extend_from_slice(value.encoded_runs);
    out
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TileAppearanceOperation {
    Appearance(u32),
    RepeatPrevious { additional_minus_one: u8 },
}

#[derive(Debug, Clone, PartialEq, Eq)]
/// A turf stream (`0x0061`, and the cells a scroll adds in `0x0014`): the 0-based origin of the region it fills (x, y, z),
/// then the region's cells row by row (x fastest) as runs. DreamDaemon 516.1687 sends the region around the eye, not the
/// world (`fixtures/byond-516/net_bigmap_probe.dm`, a 100x100x2 world with view 7: a 27x27 region at origin (37,37,0) for
/// an eye at (50,50,0), and (0,73,1) for an eye at (2,96,1), clamped to the map). Older captures (maps no larger than the
/// region, first turf appearance 0) read the same either way.
pub struct DecodedTileAppearanceOperations {
    pub origin: [u16; 3],
    pub first_appearance: u32,
    pub operations: Vec<TileAppearanceOperation>,
}

/// The runs DreamDaemon 516.1687 writes for `cells` (turf streams and the instances of `0x0020`): each value written out,
/// then up to 255 more of it as one repeat (`ffffffff` and the count less one), a single repeat written out again (four
/// bytes, not five) except at the stream's end, and past 256 cells the value written out again (`net_bigmap_probe.dm`: a
/// 729-cell area is `0 rFE 0 rFE 0 rD7`, a run of two turfs `0 0`, the same run ending the stream `0 r0`). The first
/// operation is the first cell's value.
pub fn tile_run_operations(cells: &[u32]) -> Vec<TileAppearanceOperation> {
    let mut operations = Vec::new();
    let mut at = 0;
    while at < cells.len() {
        let value = cells[at];
        let mut run = 1;
        while at + run < cells.len() && cells[at + run] == value && run < 256 {
            run += 1;
        }
        operations.push(TileAppearanceOperation::Appearance(value));
        let last = at + run == cells.len();
        match run - 1 {
            0 => {}
            1 if !last => operations.push(TileAppearanceOperation::Appearance(value)),
            more => operations.push(TileAppearanceOperation::RepeatPrevious {
                additional_minus_one: (more - 1) as u8,
            }),
        }
        at += run;
    }
    operations
}

/// A turf stream payload (`0x0061` / `0x0014`) for `cells` of the region at `origin` (see
/// [`DecodedTileAppearanceOperations`]). `cells` must not be empty.
pub fn encode_tile_region(origin: [u16; 3], cells: &[u32]) -> Vec<u8> {
    let mut operations = tile_run_operations(cells);
    let first_appearance = match operations.first() {
        Some(TileAppearanceOperation::Appearance(id)) => *id,
        _ => 0,
    };
    if !operations.is_empty() {
        operations.remove(0);
    }
    encode_tile_appearance_operations(&DecodedTileAppearanceOperations {
        origin,
        first_appearance,
        operations,
    })
}

pub fn decode_tile_appearance_operations(
    payload: &[u8],
) -> Result<DecodedTileAppearanceOperations, DecodeError> {
    let stream = decode_tile_appearance_stream(payload)?;
    let mut input = stream.encoded_runs;
    let mut operations = Vec::new();
    while !input.is_empty() {
        if input.len() < 4 {
            return Err(DecodeError::InvalidInitializationPacket);
        }
        let value = u32::from_le_bytes(input[..4].try_into().expect("length checked"));
        input = &input[4..];
        if value == u32::MAX {
            let (&count, tail) = input
                .split_first()
                .ok_or(DecodeError::InvalidInitializationPacket)?;
            operations.push(TileAppearanceOperation::RepeatPrevious {
                additional_minus_one: count,
            });
            input = tail;
        } else {
            operations.push(TileAppearanceOperation::Appearance(value));
        }
    }
    let word = |at: usize| u16::from_le_bytes([stream.header[at], stream.header[at + 1]]);
    Ok(DecodedTileAppearanceOperations {
        origin: [word(0), word(2), word(4)],
        first_appearance: u32::from_le_bytes(stream.header[6..].try_into().expect("fixed header")),
        operations,
    })
}

pub fn encode_tile_appearance_operations(value: &DecodedTileAppearanceOperations) -> Vec<u8> {
    let mut out = Vec::new();
    for word in value.origin {
        out.extend_from_slice(&word.to_le_bytes());
    }
    out.extend_from_slice(&value.first_appearance.to_le_bytes());
    for operation in &value.operations {
        match operation {
            TileAppearanceOperation::Appearance(id) => out.extend_from_slice(&id.to_le_bytes()),
            TileAppearanceOperation::RepeatPrevious {
                additional_minus_one,
            } => {
                out.extend_from_slice(&u32::MAX.to_le_bytes());
                out.push(*additional_minus_one);
            }
        }
    }
    out
}

pub fn expand_tile_appearance_operations(
    value: &DecodedTileAppearanceOperations,
    expected_tiles: usize,
) -> Result<Vec<u32>, DecodeError> {
    let mut tiles = vec![value.first_appearance];
    for operation in &value.operations {
        match *operation {
            TileAppearanceOperation::Appearance(id) => tiles.push(id),
            TileAppearanceOperation::RepeatPrevious {
                additional_minus_one,
            } => {
                let previous = *tiles
                    .last()
                    .ok_or(DecodeError::InvalidInitializationPacket)?;
                tiles.extend(std::iter::repeat_n(
                    previous,
                    usize::from(additional_minus_one) + 1,
                ));
            }
        }
        if tiles.len() > expected_tiles {
            return Err(DecodeError::InvalidInitializationPacket);
        }
    }
    if tiles.len() != expected_tiles {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    Ok(tiles)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AreaInstanceAppearance {
    pub instance_id: u32,
    pub appearance_id: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AreaComposition {
    pub instance_operations: Vec<TileAppearanceOperation>,
    pub mappings: Vec<AreaInstanceAppearance>,
}

/// Decode `0x0020` without world dimensions by locating the unique boundary
/// between the variable-width operation stream and its counted mapping tail.
pub fn decode_area_composition_structural(payload: &[u8]) -> Result<AreaComposition, DecodeError> {
    let mut offset = 0;
    let mut operations = Vec::new();
    loop {
        if payload.len() >= offset + 2 {
            let count = usize::from(u16::from_le_bytes([payload[offset], payload[offset + 1]]));
            if payload.len().checked_sub(offset + 2) == count.checked_mul(8) {
                let mappings = payload[offset + 2..]
                    .chunks_exact(8)
                    .map(|record| AreaInstanceAppearance {
                        instance_id: u32::from_le_bytes(
                            record[..4].try_into().expect("chunk size"),
                        ),
                        appearance_id: u32::from_le_bytes(
                            record[4..].try_into().expect("chunk size"),
                        ),
                    })
                    .collect();
                return Ok(AreaComposition {
                    instance_operations: operations.clone(),
                    mappings,
                });
            }
        }
        if offset == payload.len() {
            break;
        }
        if payload.len() < offset + 4 {
            break;
        }
        let value = u32::from_le_bytes(
            payload[offset..offset + 4]
                .try_into()
                .expect("length checked"),
        );
        offset += 4;
        if value == u32::MAX {
            if operations.is_empty() {
                break;
            }
            let Some(&count) = payload.get(offset) else {
                break;
            };
            offset += 1;
            operations.push(TileAppearanceOperation::RepeatPrevious {
                additional_minus_one: count,
            });
        } else {
            operations.push(TileAppearanceOperation::Appearance(value));
        }
    }
    Err(DecodeError::InvalidInitializationPacket)
}

pub fn validate_area_composition_tiles(
    value: &AreaComposition,
    expected_tiles: usize,
) -> Result<(), DecodeError> {
    let mut produced = 0usize;
    for operation in &value.instance_operations {
        produced = produced
            .checked_add(match operation {
                TileAppearanceOperation::Appearance(_) => 1,
                TileAppearanceOperation::RepeatPrevious {
                    additional_minus_one,
                } => {
                    if produced == 0 {
                        return Err(DecodeError::InvalidInitializationPacket);
                    }
                    usize::from(*additional_minus_one) + 1
                }
            })
            .ok_or(DecodeError::InvalidInitializationPacket)?;
        if produced > expected_tiles {
            return Err(DecodeError::InvalidInitializationPacket);
        }
    }
    if produced != expected_tiles {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    Ok(())
}

/// Expand dense area-instance operations to one instance identifier per tile.
pub fn expand_area_composition_instances(
    value: &AreaComposition,
    expected_tiles: usize,
) -> Result<Vec<u32>, DecodeError> {
    validate_area_composition_tiles(value, expected_tiles)?;
    let mut instances = Vec::with_capacity(expected_tiles);
    for operation in &value.instance_operations {
        match *operation {
            TileAppearanceOperation::Appearance(id) => instances.push(id),
            TileAppearanceOperation::RepeatPrevious {
                additional_minus_one,
            } => {
                let previous = *instances
                    .last()
                    .ok_or(DecodeError::InvalidInitializationPacket)?;
                instances.extend(std::iter::repeat_n(
                    previous,
                    usize::from(additional_minus_one) + 1,
                ));
            }
        }
    }
    Ok(instances)
}

pub fn decode_area_composition(
    payload: &[u8],
    expected_tiles: usize,
) -> Result<AreaComposition, DecodeError> {
    if let Ok(value) = decode_area_composition_structural(payload)
        && validate_area_composition_tiles(&value, expected_tiles).is_ok()
    {
        return Ok(value);
    }
    let mut offset = 0;
    let mut produced = 0;
    let mut operations = Vec::new();
    while produced < expected_tiles {
        if payload.len() < offset + 4 {
            return Err(DecodeError::InvalidInitializationPacket);
        }
        let value = u32::from_le_bytes(
            payload[offset..offset + 4]
                .try_into()
                .expect("length checked"),
        );
        offset += 4;
        if value == u32::MAX {
            if operations.is_empty() {
                return Err(DecodeError::InvalidInitializationPacket);
            }
            let count = *payload
                .get(offset)
                .ok_or(DecodeError::InvalidInitializationPacket)?;
            offset += 1;
            produced += usize::from(count) + 1;
            operations.push(TileAppearanceOperation::RepeatPrevious {
                additional_minus_one: count,
            });
        } else {
            produced += 1;
            operations.push(TileAppearanceOperation::Appearance(value));
        }
        if produced > expected_tiles {
            return Err(DecodeError::InvalidInitializationPacket);
        }
    }
    if payload.len() < offset + 2 {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    let count = u16::from_le_bytes(
        payload[offset..offset + 2]
            .try_into()
            .expect("length checked"),
    ) as usize;
    offset += 2;
    if payload.len() != offset + count * 8 {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    let mappings = payload[offset..]
        .chunks_exact(8)
        .map(|record| AreaInstanceAppearance {
            instance_id: u32::from_le_bytes(record[..4].try_into().expect("chunk size")),
            appearance_id: u32::from_le_bytes(record[4..].try_into().expect("chunk size")),
        })
        .collect();
    Ok(AreaComposition {
        instance_operations: operations,
        mappings,
    })
}

pub fn encode_area_composition(value: &AreaComposition) -> Result<Vec<u8>, DecodeError> {
    let count = u16::try_from(value.mappings.len())
        .map_err(|_| DecodeError::InvalidInitializationPacket)?;
    let mut out = Vec::new();
    for operation in &value.instance_operations {
        match operation {
            TileAppearanceOperation::Appearance(id) => out.extend_from_slice(&id.to_le_bytes()),
            TileAppearanceOperation::RepeatPrevious {
                additional_minus_one,
            } => {
                out.extend_from_slice(&u32::MAX.to_le_bytes());
                out.push(*additional_minus_one);
            }
        }
    }
    out.extend_from_slice(&count.to_le_bytes());
    for mapping in &value.mappings {
        out.extend_from_slice(&mapping.instance_id.to_le_bytes());
        out.extend_from_slice(&mapping.appearance_id.to_le_bytes());
    }
    Ok(out)
}

pub fn decode_map_initialization_prefix(
    payload: &[u8],
) -> Result<MapInitializationPrefix<'_>, DecodeError> {
    if payload.len() < 12 {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    let mut words = [0_u16; 5];
    for (index, word) in words.iter_mut().enumerate() {
        let offset = 2 + index * 2;
        *word = u16::from_be_bytes([payload[offset], payload[offset + 1]]);
    }
    Ok(MapInitializationPrefix {
        little_endian_word: u16::from_le_bytes([payload[0], payload[1]]),
        big_endian_words: words,
        opaque_body: &payload[12..],
    })
}

pub fn encode_map_initialization_prefix_payload(value: MapInitializationPrefix<'_>) -> Vec<u8> {
    let mut payload = Vec::with_capacity(12 + value.opaque_body.len());
    payload.extend_from_slice(&value.little_endian_word.to_le_bytes());
    for word in value.big_endian_words {
        payload.extend_from_slice(&word.to_be_bytes());
    }
    payload.extend_from_slice(value.opaque_body);
    payload
}

/// Observed first byte of a `0x0007` map/world update. Initialization uses
/// `0xe7`; post-login movement and appearance reassignment use distinct forms.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MapUpdateForm {
    Initialization,
    AppearanceChange,
    SpatialChange,
    Detach,
    Reinsertion,
    ContainerRelocation,
    TurfRelocation,
    VisibilityChange,
    AtomLifecycle,
    Unknown(u8),
}

/// Coordinate axis selected by the two proven spatial discriminators.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpatialUpdateAxis {
    Horizontal,
    Vertical,
}

/// Evidence available for an otherwise opaque `0x0007` payload. These names
/// describe only the packet length correlated with a retained event log; the
/// plaintext bodies were not retained, so no field or state effect is implied.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpaqueMapUpdateEvidence {
    DetachSized,
    ReinsertionSized,
    Uncorrelated,
}

/// Quality of the retained detach/reinsertion evidence. Only event ordering
/// and payload lengths survived; no plaintext vector or receiver branch was
/// recovered that supports field parsing or state mutation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MapDetachReinsertGrammarEvidence {
    CapturedExactBodies,
}

pub const MAP_DETACH_REINSERT_GRAMMAR_EVIDENCE_516_1687: MapDetachReinsertGrammarEvidence =
    MapDetachReinsertGrammarEvidence::CapturedExactBodies;

/// Machine-readable boundary for the fixed `0x0007` relocation family.
/// Receiver-backed forms contain one operation for the connection-implicit
/// target; no child-reference or record-count branch is proven.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MapRelocationGrammarBoundary5161687 {
    pub fixed_lengths: [usize; 5],
    pub operations_per_payload: usize,
    pub has_explicit_child_reference: bool,
    pub has_record_count: bool,
}

pub const MAP_RELOCATION_GRAMMAR_BOUNDARY_516_1687: MapRelocationGrammarBoundary5161687 =
    MapRelocationGrammarBoundary5161687 {
        fixed_lengths: [47, 53, 57, 95, 105],
        operations_per_payload: 1,
        has_explicit_child_reference: false,
        has_record_count: false,
    };

pub fn classify_map_update(payload: &[u8]) -> Result<MapUpdateForm, DecodeError> {
    let opcode = *payload
        .first()
        .ok_or(DecodeError::InvalidInitializationPacket)?;
    Ok(match opcode {
        0xe7 => MapUpdateForm::Initialization,
        // The discriminator alone is insufficient: detach/reinsertion are
        // observed at other lengths and their leading byte was not retained.
        // Require the complete proven shape so a future/opaque form sharing a
        // selector remains lossless instead of being rejected by the narrow
        // field decoder.
        0x01 if payload.len() == 22 => MapUpdateForm::AppearanceChange,
        // Retained 516.1687 captures use 0x03 for an X-only transition and
        // 0x05 when Y also changes. Both share the same 60-byte layout and
        // duplicated coordinate fields.
        0x03 | 0x05 if matches!(payload.len(), 60 | 77) => MapUpdateForm::SpatialChange,
        0 if payload == [0; 12] => MapUpdateForm::Detach,
        0x67 if payload.len() == 105 => MapUpdateForm::Reinsertion,
        0x67 if payload.len() == 57 => MapUpdateForm::ContainerRelocation,
        0x07 if matches!(payload.len(), 47 | 53) => MapUpdateForm::ContainerRelocation,
        0x07 if payload.len() == 95 => MapUpdateForm::TurfRelocation,
        1 if matches!(payload.len(), 20 | 25) => MapUpdateForm::VisibilityChange,
        1 if matches!(payload.len(), 18 | 34 | 65)
            && decode_atom_lifecycle_payload_bounded(payload, payload.len()).is_ok() =>
        {
            MapUpdateForm::AtomLifecycle
        }
        other => MapUpdateForm::Unknown(other),
    })
}

/// Proven coordinate replicas in the 60-byte `0x0007` spatial form. Both
/// coordinates are zero-based. Other fields remain intentionally opaque.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpatialUpdateCoordinates {
    pub x_minus_one: u16,
    pub y_minus_one: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContainerRelocationSource {
    Detached,
    Turf,
    Container,
}

/// The first byte consumed by the pinned `0x0007` receiver is a bit mask, not
/// a relocation opcode. Names below describe instruction-proven parser/state
/// behavior; the DM-facing purpose of the affected client globals is unknown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MapUpdateHeaderFlags(u8);

impl MapUpdateHeaderFlags {
    pub const RESET_GLOBAL_U16: u8 = 0x01;
    pub const READ_PRIMARY_U16_PAIR: u8 = 0x02;
    pub const READ_SECONDARY_U16_PAIR: u8 = 0x04;
    pub const SKIP_TWO_BYTES_A: u8 = 0x08;
    pub const SKIP_TWO_BYTES_B: u8 = 0x10;
    pub const READ_CLIENT_STATE_BYTE: u8 = 0x20;
    pub const READ_GENERIC_VALUE: u8 = 0x40;
    pub const READ_EXTENDED_MASK: u8 = 0x80;

    #[must_use]
    pub const fn new(raw: u8) -> Self {
        Self(raw)
    }

    #[must_use]
    pub const fn raw(self) -> u8 {
        self.0
    }

    #[must_use]
    pub const fn contains(self, bit: u8) -> bool {
        self.0 & bit != 0
    }

    /// Bytes consumed directly by the fixed-width top-level branches. The
    /// nested/extended blocks are variable and deliberately excluded.
    #[must_use]
    pub const fn direct_optional_width(self) -> usize {
        let mut width = 0;
        if self.contains(Self::READ_PRIMARY_U16_PAIR) {
            width += 4;
        }
        if self.contains(Self::READ_SECONDARY_U16_PAIR) {
            width += 4;
        }
        if self.contains(Self::SKIP_TWO_BYTES_A) {
            width += 2;
        }
        if self.contains(Self::SKIP_TWO_BYTES_B) {
            width += 2;
        }
        if self.contains(Self::READ_CLIENT_STATE_BYTE) {
            width += 1;
        }
        width
    }
}

/// Secondary mask read when [`MapUpdateHeaderFlags::READ_EXTENDED_MASK`] is
/// set. Widths are for the pinned 516.1687 (`>= 0x01c7`) receiver branches.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MapUpdateExtendedFlags(u8);

impl MapUpdateExtendedFlags {
    pub const READ_CLIENT_BYTE_221: u8 = 0x01;
    pub const READ_CLIENT_BYTE_222: u8 = 0x02;
    pub const READ_CLIENT_WORD_21C: u8 = 0x04;
    pub const READ_PRIMARY_VIEW_QUAD: u8 = 0x08;
    pub const READ_VIEW_ORIGIN_PAIR: u8 = 0x10;
    pub const READ_VIEW_DELTA_QUAD: u8 = 0x20;
    pub const READ_PIXEL_BOUNDS_QUAD: u8 = 0x40;
    /// Tested by no branch before the next counted section in 516.1687.
    pub const RESERVED_80: u8 = 0x80;

    #[must_use]
    pub const fn new(raw: u8) -> Self {
        Self(raw)
    }

    #[must_use]
    pub const fn raw(self) -> u8 {
        self.0
    }

    #[must_use]
    pub const fn contains(self, bit: u8) -> bool {
        self.0 & bit != 0
    }

    #[must_use]
    pub const fn payload_width_516_1687(self) -> usize {
        let mut width = 0;
        if self.contains(Self::READ_CLIENT_BYTE_221) {
            width += 1;
        }
        if self.contains(Self::READ_CLIENT_BYTE_222) {
            width += 1;
        }
        if self.contains(Self::READ_CLIENT_WORD_21C) {
            width += 4;
        }
        if self.contains(Self::READ_PRIMARY_VIEW_QUAD) {
            width += 8;
        }
        if self.contains(Self::READ_VIEW_ORIGIN_PAIR) {
            width += 4;
        }
        if self.contains(Self::READ_VIEW_DELTA_QUAD) {
            width += 8;
        }
        if self.contains(Self::READ_PIXEL_BOUNDS_QUAD) {
            width += 8;
        }
        width
    }
}

/// Static compatibility boundary for the outer `0x40` value decoder. It is
/// BYOND's internal 42-way IValue grammar, not the five-tag C-to-S value wire
/// grammar, so reusing `ClientTypedValue` would corrupt valid map traffic.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MapUpdateGenericValueEvidence5161687 {
    InternalIValue42TypeSwitchNotClientFiveTag,
}

pub const MAP_UPDATE_GENERIC_VALUE_EVIDENCE_516_1687: MapUpdateGenericValueEvidence5161687 =
    MapUpdateGenericValueEvidence5161687::InternalIValue42TypeSwitchNotClientFiveTag;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MapInternalValue {
    Tag1 {
        word: u32,
        reference: u32,
    },
    Tag2 {
        first: u32,
        metadata: u32,
        second: u32,
    },
    Tag3 {
        first: u32,
        metadata: u32,
        second: u32,
    },
    Tag4 {
        first: u32,
        second: u32,
    },
    Text(Vec<u8>),
    Tag12Word(u32),
    List(Vec<MapInternalValue>),
    NumberBits(u32),
    /// The pinned switch consumes no body for every other tag, including zero
    /// and values above 42.
    Reserved(u8),
}

/// Connection-global value committed by the `0x0007` receiver only after the
/// complete packet has decoded successfully (`0x1004a49c`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MapInternalValueState {
    current: Option<MapInternalValue>,
}

impl MapInternalValueState {
    #[must_use]
    pub const fn current(&self) -> Option<&MapInternalValue> {
        self.current.as_ref()
    }

    pub fn commit(&mut self, value: MapInternalValue) {
        self.current = Some(value);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MapInternalValueCodecContext {
    pub reference_width: LifecycleReferenceWidth,
    pub maximum_depth: usize,
    pub maximum_list_count: usize,
}

fn read_map_internal_reference(
    reader: &mut crate::codec::WireReader<'_>,
    width: LifecycleReferenceWidth,
) -> Result<u32, crate::codec::WireError> {
    Ok(match width {
        LifecycleReferenceWidth::CompactU16 => u32::from(reader.read_u16_le()?),
        LifecycleReferenceWidth::ExtendedU32 => reader.read_u32_le()?,
    })
}

pub(crate) fn decode_map_internal_value_reader(
    reader: &mut crate::codec::WireReader<'_>,
    context: MapInternalValueCodecContext,
    depth: usize,
) -> Result<MapInternalValue, crate::codec::WireError> {
    if depth > context.maximum_depth {
        return Err(crate::codec::WireError::InvalidValue {
            offset: reader.position(),
            field: "map internal value recursion depth",
        });
    }
    let tag = reader.read_u8()?;
    Ok(match tag {
        1 => MapInternalValue::Tag1 {
            word: reader.read_u32_le()?,
            reference: read_map_internal_reference(reader, context.reference_width)?,
        },
        2 | 3 => {
            let first = read_map_internal_reference(reader, context.reference_width)?;
            let metadata = reader.read_u32_le()?;
            let second = read_map_internal_reference(reader, context.reference_width)?;
            if tag == 2 {
                MapInternalValue::Tag2 {
                    first,
                    metadata,
                    second,
                }
            } else {
                MapInternalValue::Tag3 {
                    first,
                    metadata,
                    second,
                }
            }
        }
        4 => MapInternalValue::Tag4 {
            first: read_map_internal_reference(reader, context.reference_width)?,
            second: read_map_internal_reference(reader, context.reference_width)?,
        },
        6 => MapInternalValue::Text(reader.read_c_bytes()?.to_vec()),
        12 => MapInternalValue::Tag12Word(reader.read_u32_le()?),
        15 => {
            let count = usize::from(reader.read_u16_le()?);
            if count > context.maximum_list_count {
                return Err(crate::codec::WireError::InvalidValue {
                    offset: reader.position() - 2,
                    field: "map internal value list count",
                });
            }
            let mut values = Vec::with_capacity(count);
            for _ in 0..count {
                values.push(decode_map_internal_value_reader(
                    reader,
                    context,
                    depth + 1,
                )?);
            }
            MapInternalValue::List(values)
        }
        42 => MapInternalValue::NumberBits(reader.read_u32_le()?),
        other => MapInternalValue::Reserved(other),
    })
}

pub fn decode_map_internal_value(
    payload: &[u8],
    context: MapInternalValueCodecContext,
) -> Result<MapInternalValue, crate::codec::WireError> {
    let mut reader = crate::codec::WireReader::new(payload);
    let value = decode_map_internal_value_reader(&mut reader, context, 0)?;
    reader.finish()?;
    Ok(value)
}

fn write_map_internal_reference(
    writer: &mut crate::codec::WireWriter,
    value: u32,
    width: LifecycleReferenceWidth,
) -> Result<(), crate::codec::WireError> {
    match width {
        LifecycleReferenceWidth::CompactU16 => {
            writer.write_u16_le(u16::try_from(value).map_err(|_| {
                crate::codec::WireError::InvalidValue {
                    offset: writer.len(),
                    field: "compact map internal value reference",
                }
            })?)
        }
        LifecycleReferenceWidth::ExtendedU32 => writer.write_u32_le(value),
    }
    Ok(())
}

pub(crate) fn encode_map_internal_value_into(
    value: &MapInternalValue,
    writer: &mut crate::codec::WireWriter,
    context: MapInternalValueCodecContext,
    depth: usize,
) -> Result<(), crate::codec::WireError> {
    if depth > context.maximum_depth {
        return Err(crate::codec::WireError::InvalidValue {
            offset: writer.len(),
            field: "map internal value recursion depth",
        });
    }
    match value {
        MapInternalValue::Tag1 { word, reference } => {
            writer.write_u8(1);
            writer.write_u32_le(*word);
            write_map_internal_reference(writer, *reference, context.reference_width)?;
        }
        MapInternalValue::Tag2 {
            first,
            metadata,
            second,
        }
        | MapInternalValue::Tag3 {
            first,
            metadata,
            second,
        } => {
            writer.write_u8(if matches!(value, MapInternalValue::Tag2 { .. }) {
                2
            } else {
                3
            });
            write_map_internal_reference(writer, *first, context.reference_width)?;
            writer.write_u32_le(*metadata);
            write_map_internal_reference(writer, *second, context.reference_width)?;
        }
        MapInternalValue::Tag4 { first, second } => {
            writer.write_u8(4);
            write_map_internal_reference(writer, *first, context.reference_width)?;
            write_map_internal_reference(writer, *second, context.reference_width)?;
        }
        MapInternalValue::Text(bytes) => {
            writer.write_u8(6);
            writer.write_c_bytes(bytes)?;
        }
        MapInternalValue::Tag12Word(word) => {
            writer.write_u8(12);
            writer.write_u32_le(*word);
        }
        MapInternalValue::List(values) => {
            if values.len() > context.maximum_list_count || values.len() > usize::from(u16::MAX) {
                return Err(crate::codec::WireError::InvalidValue {
                    offset: writer.len(),
                    field: "map internal value list count",
                });
            }
            writer.write_u8(15);
            writer.write_u16_le(values.len() as u16);
            for child in values {
                encode_map_internal_value_into(child, writer, context, depth + 1)?;
            }
        }
        MapInternalValue::NumberBits(bits) => {
            writer.write_u8(42);
            writer.write_u32_le(*bits);
        }
        MapInternalValue::Reserved(tag) => writer.write_u8(*tag),
    }
    Ok(())
}

pub fn encode_map_internal_value(
    value: &MapInternalValue,
    context: MapInternalValueCodecContext,
) -> Result<Vec<u8>, crate::codec::WireError> {
    let mut writer = crate::codec::WireWriter::new();
    encode_map_internal_value_into(value, &mut writer, context, 0)?;
    Ok(writer.into_inner())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MapUpdateExtendedPayload5161687 {
    pub flags: MapUpdateExtendedFlags,
    pub client_byte_221: Option<u8>,
    pub client_byte_222: Option<u8>,
    pub client_word_21c: Option<u32>,
    pub primary_view_quad: Option<[u16; 4]>,
    pub view_origin_pair: Option<[u16; 2]>,
    pub view_delta_quad: Option<[u16; 4]>,
    pub pixel_bounds_quad: Option<[u16; 4]>,
}

/// The block a world update carries when header bit 0x02 or 0x04 is set (the eye moved). Read by the receiver at VA
/// `0x100489e6`..`0x10048c22` of the pinned `byondcore.dll` (client build >= 0x611, revision >= 0x0203), in this order: a
/// `u8` that is nonzero when the eye is the client's own mob, else a `u8` reference type and a `u32` reference follow; a
/// `u8` state byte; two `u32` words (stored together as one 64-bit value); two `f32` scalars (`0x1041ad80`, `0x1041ad84`);
/// the eye's `x` and `y` (0-based). 22 bytes when the eye is the mob: every eye move of the DreamDaemon scene captures
/// (`captures/headless-net-scene-516.1687`) is `01 03 46|02 00.. 00 00.. 00000000 00000042 x y` (scalars 0.0 and 32.0).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MapUpdateCommonBlock5161687 {
    pub eye_is_mob: u8,
    /// `(type, reference)` of the eye, present exactly when `eye_is_mob` is 0.
    pub eye: Option<(u8, u32)>,
    pub state_byte: u8,
    pub words: [u32; 2],
    /// Raw `f32` bits.
    pub scalars: [u32; 2],
    pub position: [u16; 2],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MapUpdatePrefix5161687 {
    pub flags: MapUpdateHeaderFlags,
    pub primary_pair: Option<[u16; 2]>,
    pub secondary_pair: Option<[u16; 2]>,
    pub common: Option<MapUpdateCommonBlock5161687>,
    pub skipped_a: Option<[u8; 2]>,
    pub skipped_b: Option<[u8; 2]>,
    pub client_state_byte: Option<u8>,
    pub global_value: Option<MapInternalValue>,
    pub extended: Option<MapUpdateExtendedPayload5161687>,
}

fn read_u16_array<const N: usize>(
    reader: &mut crate::codec::WireReader<'_>,
) -> Result<[u16; N], crate::codec::WireError> {
    let mut values = [0; N];
    for value in &mut values {
        *value = reader.read_u16_le()?;
    }
    Ok(values)
}

pub fn decode_map_update_prefix_516_1687(
    payload: &[u8],
    value_context: MapInternalValueCodecContext,
) -> Result<(MapUpdatePrefix5161687, &[u8]), crate::codec::WireError> {
    let mut reader = crate::codec::WireReader::new(payload);
    let flags = MapUpdateHeaderFlags::new(reader.read_u8()?);
    let primary_pair = flags
        .contains(MapUpdateHeaderFlags::READ_PRIMARY_U16_PAIR)
        .then(|| read_u16_array::<2>(&mut reader))
        .transpose()?;
    let secondary_pair = flags
        .contains(MapUpdateHeaderFlags::READ_SECONDARY_U16_PAIR)
        .then(|| read_u16_array::<2>(&mut reader))
        .transpose()?;
    let common = if flags.raw() & 0x06 != 0 {
        let eye_is_mob = reader.read_u8()?;
        let eye = if eye_is_mob == 0 { Some((reader.read_u8()?, reader.read_u32_le()?)) } else { None };
        Some(MapUpdateCommonBlock5161687 {
            eye_is_mob,
            eye,
            state_byte: reader.read_u8()?,
            words: [reader.read_u32_le()?, reader.read_u32_le()?],
            scalars: [reader.read_u32_le()?, reader.read_u32_le()?],
            position: read_u16_array::<2>(&mut reader)?,
        })
    } else {
        None
    };
    let skipped_a = flags
        .contains(MapUpdateHeaderFlags::SKIP_TWO_BYTES_A)
        .then(|| reader.read_array::<2>())
        .transpose()?;
    let skipped_b = flags
        .contains(MapUpdateHeaderFlags::SKIP_TWO_BYTES_B)
        .then(|| reader.read_array::<2>())
        .transpose()?;
    let client_state_byte = flags
        .contains(MapUpdateHeaderFlags::READ_CLIENT_STATE_BYTE)
        .then(|| reader.read_u8())
        .transpose()?;
    let global_value = flags
        .contains(MapUpdateHeaderFlags::READ_GENERIC_VALUE)
        .then(|| decode_map_internal_value_reader(&mut reader, value_context, 0))
        .transpose()?;
    let extended = if flags.contains(MapUpdateHeaderFlags::READ_EXTENDED_MASK) {
        let extended_flags = MapUpdateExtendedFlags::new(reader.read_u8()?);
        Some(MapUpdateExtendedPayload5161687 {
            flags: extended_flags,
            client_byte_221: extended_flags
                .contains(MapUpdateExtendedFlags::READ_CLIENT_BYTE_221)
                .then(|| reader.read_u8())
                .transpose()?,
            client_byte_222: extended_flags
                .contains(MapUpdateExtendedFlags::READ_CLIENT_BYTE_222)
                .then(|| reader.read_u8())
                .transpose()?,
            client_word_21c: extended_flags
                .contains(MapUpdateExtendedFlags::READ_CLIENT_WORD_21C)
                .then(|| reader.read_u32_le())
                .transpose()?,
            primary_view_quad: extended_flags
                .contains(MapUpdateExtendedFlags::READ_PRIMARY_VIEW_QUAD)
                .then(|| read_u16_array::<4>(&mut reader))
                .transpose()?,
            view_origin_pair: extended_flags
                .contains(MapUpdateExtendedFlags::READ_VIEW_ORIGIN_PAIR)
                .then(|| read_u16_array::<2>(&mut reader))
                .transpose()?,
            view_delta_quad: extended_flags
                .contains(MapUpdateExtendedFlags::READ_VIEW_DELTA_QUAD)
                .then(|| read_u16_array::<4>(&mut reader))
                .transpose()?,
            pixel_bounds_quad: extended_flags
                .contains(MapUpdateExtendedFlags::READ_PIXEL_BOUNDS_QUAD)
                .then(|| read_u16_array::<4>(&mut reader))
                .transpose()?,
        })
    } else {
        None
    };
    let remainder = &payload[reader.position()..];
    Ok((
        MapUpdatePrefix5161687 {
            flags,
            primary_pair,
            secondary_pair,
            common,
            skipped_a,
            skipped_b,
            client_state_byte,
            global_value,
            extended,
        },
        remainder,
    ))
}

fn write_u16_array<const N: usize>(writer: &mut crate::codec::WireWriter, values: [u16; N]) {
    for value in values {
        writer.write_u16_le(value);
    }
}

pub fn encode_map_update_prefix_516_1687(
    prefix: &MapUpdatePrefix5161687,
    value_context: MapInternalValueCodecContext,
) -> Result<Vec<u8>, crate::codec::WireError> {
    let invalid = |field| crate::codec::WireError::InvalidValue { offset: 0, field };
    let has_common = prefix.flags.raw() & 0x06 != 0;
    if prefix.primary_pair.is_some()
        != prefix
            .flags
            .contains(MapUpdateHeaderFlags::READ_PRIMARY_U16_PAIR)
        || prefix.secondary_pair.is_some()
            != prefix
                .flags
                .contains(MapUpdateHeaderFlags::READ_SECONDARY_U16_PAIR)
        || prefix.common.is_some() != has_common
        || prefix.skipped_a.is_some()
            != prefix
                .flags
                .contains(MapUpdateHeaderFlags::SKIP_TWO_BYTES_A)
        || prefix.skipped_b.is_some()
            != prefix
                .flags
                .contains(MapUpdateHeaderFlags::SKIP_TWO_BYTES_B)
        || prefix.client_state_byte.is_some()
            != prefix
                .flags
                .contains(MapUpdateHeaderFlags::READ_CLIENT_STATE_BYTE)
        || prefix.global_value.is_some()
            != prefix
                .flags
                .contains(MapUpdateHeaderFlags::READ_GENERIC_VALUE)
        || prefix.extended.is_some()
            != prefix
                .flags
                .contains(MapUpdateHeaderFlags::READ_EXTENDED_MASK)
    {
        return Err(invalid("map update prefix flag/presence consistency"));
    }
    let mut writer = crate::codec::WireWriter::new();
    writer.write_u8(prefix.flags.raw());
    if let Some(values) = prefix.primary_pair {
        write_u16_array(&mut writer, values);
    }
    if let Some(values) = prefix.secondary_pair {
        write_u16_array(&mut writer, values);
    }
    if let Some(common) = &prefix.common {
        if (common.eye_is_mob == 0) != common.eye.is_some() {
            return Err(invalid("map update eye presence"));
        }
        writer.write_u8(common.eye_is_mob);
        if let Some((kind, reference)) = common.eye {
            writer.write_u8(kind);
            writer.write_u32_le(reference);
        }
        writer.write_u8(common.state_byte);
        for word in common.words.into_iter().chain(common.scalars) {
            writer.write_u32_le(word);
        }
        write_u16_array(&mut writer, common.position);
    }
    if let Some(bytes) = prefix.skipped_a {
        writer.write_slice(&bytes);
    }
    if let Some(bytes) = prefix.skipped_b {
        writer.write_slice(&bytes);
    }
    if let Some(value) = prefix.client_state_byte {
        writer.write_u8(value);
    }
    if let Some(value) = &prefix.global_value {
        encode_map_internal_value_into(value, &mut writer, value_context, 0)?;
    }
    if let Some(extended) = &prefix.extended {
        let f = extended.flags;
        if extended.client_byte_221.is_some()
            != f.contains(MapUpdateExtendedFlags::READ_CLIENT_BYTE_221)
            || extended.client_byte_222.is_some()
                != f.contains(MapUpdateExtendedFlags::READ_CLIENT_BYTE_222)
            || extended.client_word_21c.is_some()
                != f.contains(MapUpdateExtendedFlags::READ_CLIENT_WORD_21C)
            || extended.primary_view_quad.is_some()
                != f.contains(MapUpdateExtendedFlags::READ_PRIMARY_VIEW_QUAD)
            || extended.view_origin_pair.is_some()
                != f.contains(MapUpdateExtendedFlags::READ_VIEW_ORIGIN_PAIR)
            || extended.view_delta_quad.is_some()
                != f.contains(MapUpdateExtendedFlags::READ_VIEW_DELTA_QUAD)
            || extended.pixel_bounds_quad.is_some()
                != f.contains(MapUpdateExtendedFlags::READ_PIXEL_BOUNDS_QUAD)
        {
            return Err(invalid("map update extended flag/presence consistency"));
        }
        writer.write_u8(f.raw());
        if let Some(v) = extended.client_byte_221 {
            writer.write_u8(v);
        }
        if let Some(v) = extended.client_byte_222 {
            writer.write_u8(v);
        }
        if let Some(v) = extended.client_word_21c {
            writer.write_u32_le(v);
        }
        if let Some(v) = extended.primary_view_quad {
            write_u16_array(&mut writer, v);
        }
        if let Some(v) = extended.view_origin_pair {
            write_u16_array(&mut writer, v);
        }
        if let Some(v) = extended.view_delta_quad {
            write_u16_array(&mut writer, v);
        }
        if let Some(v) = extended.pixel_bounds_quad {
            write_u16_array(&mut writer, v);
        }
    }
    Ok(writer.into_inner())
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MapUpdatePrefixState5161687 {
    global_value: MapInternalValueState,
}

impl MapUpdatePrefixState5161687 {
    #[must_use]
    pub const fn global_value(&self) -> &MapInternalValueState {
        &self.global_value
    }
    /// Call only after the counted tail has also validated.
    pub fn commit_validated(&mut self, prefix: &MapUpdatePrefix5161687) {
        if let Some(value) = &prefix.global_value {
            self.global_value.commit(value.clone());
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ContainerRelocationFields {
    pub header_flags: MapUpdateHeaderFlags,
    pub source: ContainerRelocationSource,
    /// Present only in the 47-byte container-to-container form. Retained
    /// nested movement vectors identify the previous container lifecycle slot
    /// at offset 17.
    pub source_container_slot: Option<u32>,
    pub coordinates: SpatialUpdateCoordinates,
    pub container_slot: u32,
}

pub fn decode_container_relocation_fields(
    payload: &[u8],
) -> Result<ContainerRelocationFields, DecodeError> {
    let source = match (payload[0], payload.len()) {
        (0x67, 57) => ContainerRelocationSource::Detached,
        (0x07, 53) => ContainerRelocationSource::Turf,
        (0x07, 47) => ContainerRelocationSource::Container,
        _ => return Err(DecodeError::InvalidInitializationPacket),
    };
    let word = |at| u16::from_le_bytes([payload[at], payload[at + 1]]);
    let x = word(1);
    let y = word(5);
    if word(32) != x || word(34) != y {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    Ok(ContainerRelocationFields {
        header_flags: MapUpdateHeaderFlags::new(payload[0]),
        source,
        source_container_slot: (source == ContainerRelocationSource::Container)
            .then(|| u32::from_le_bytes(payload[17..21].try_into().expect("length checked"))),
        coordinates: SpatialUpdateCoordinates {
            x_minus_one: x,
            y_minus_one: y,
        },
        container_slot: u32::from_le_bytes(payload[11..15].try_into().expect("length checked")),
    })
}

pub fn decode_spatial_update_coordinates(
    payload: &[u8],
) -> Result<SpatialUpdateCoordinates, DecodeError> {
    if !matches!(payload.len(), 60 | 77) {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    let x = u16::from_le_bytes([payload[23], payload[24]]);
    let y = u16::from_le_bytes([payload[25], payload[26]]);
    if x != u16::from_le_bytes([payload[35], payload[36]])
        || y != u16::from_le_bytes([payload[37], payload[38]])
    {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    Ok(SpatialUpdateCoordinates {
        x_minus_one: x,
        y_minus_one: y,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AppearanceReassignmentFields {
    pub reference: u16,
    pub appearance_id: u32,
}

pub fn decode_appearance_reassignment_fields(
    payload: &[u8],
) -> Result<AppearanceReassignmentFields, DecodeError> {
    if payload.len() != 22 || payload[0] != 1 {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    Ok(AppearanceReassignmentFields {
        reference: u16::from_le_bytes([payload[10], payload[11]]),
        appearance_id: u32::from_le_bytes(payload[12..16].try_into().expect("length checked")),
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ObjectSpatialUpdateFields {
    pub reference: u16,
    pub x_minus_one: u16,
    pub y_minus_one: u16,
}

pub fn decode_object_spatial_update_fields(
    payload: &[u8],
) -> Result<ObjectSpatialUpdateFields, DecodeError> {
    if payload.len() != 34 || payload[0..3] != [1, 0, 1] {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    let reference = u16::from_le_bytes([payload[7], payload[8]]);
    if reference != u16::from_le_bytes([payload[20], payload[21]]) {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    Ok(ObjectSpatialUpdateFields {
        reference,
        x_minus_one: u16::from_le_bytes([payload[9], payload[10]]),
        y_minus_one: u16::from_le_bytes([payload[11], payload[12]]),
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DirectionUpdateFields {
    pub reference: u16,
    pub direction: u8,
    pub appearance_id: u32,
}

pub fn decode_direction_update_fields(
    payload: &[u8],
) -> Result<DirectionUpdateFields, DecodeError> {
    if payload.len() != 29 || payload[0] != 1 {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    let reference = u16::from_le_bytes([payload[9], payload[10]]);
    if reference != u16::from_le_bytes([payload[17], payload[18]]) {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    Ok(DirectionUpdateFields {
        reference,
        direction: payload[11],
        appearance_id: u32::from_le_bytes(payload[19..23].try_into().expect("length checked")),
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CombinedObjectUpdateFields {
    pub reference: u16,
    pub x_minus_one: u16,
    pub y_minus_one: u16,
    pub direction: u8,
    pub appearance_id: u32,
}

pub fn decode_combined_object_update_fields(
    payload: &[u8],
) -> Result<CombinedObjectUpdateFields, DecodeError> {
    if payload.len() != 51 || payload[0..3] != [1, 0, 1] {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    let word = |at| u16::from_le_bytes([payload[at], payload[at + 1]]);
    let reference = word(7);
    if [20, 31, 39].into_iter().any(|at| word(at) != reference) {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    Ok(CombinedObjectUpdateFields {
        reference,
        x_minus_one: word(9),
        y_minus_one: word(11),
        direction: payload[33],
        appearance_id: u32::from_le_bytes(payload[41..45].try_into().expect("length checked")),
    })
}

/// A bounded, lossless view of the capture-backed `0x0007` forms.
///
/// The raw payload is deliberately retained: only a small set of fields in
/// these records has been proven, so rebuilding the opaque bytes would be
/// unsafe.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MapUpdatePayload<'a> {
    Initialization(MapInitializationPrefix<'a>),
    AppearanceChange {
        fields: AppearanceReassignmentFields,
        raw: &'a [u8],
    },
    SpatialChange {
        discriminator: u8,
        coordinates: SpatialUpdateCoordinates,
        raw: &'a [u8],
    },
    /// A 77-byte mob update emitted when movement/eye position and appearance
    /// change together. The appearance identifier at offset 67 matches the
    /// immediately preceding `0x0026` registration in retained captures.
    SpatialAndAppearanceChange {
        discriminator: u8,
        coordinates: SpatialUpdateCoordinates,
        appearance_id: u32,
        raw: &'a [u8],
    },
    Detach(&'a [u8]),
    WorldUpdate {
        update: Box<MapWorldUpdate5161687>,
        raw: &'a [u8],
    },
    ContainerRelocation {
        fields: ContainerRelocationFields,
        raw: &'a [u8],
    },
    VisibilityChange {
        added: bool,
        raw: &'a [u8],
    },
    AtomLifecycle(AtomLifecyclePayload<'a>),
    Unknown {
        discriminator: u8,
        raw: &'a [u8],
    },
}

impl MapUpdatePayload<'_> {
    /// Axis selected by the pinned receiver's `0x03`/`0x05` spatial branch.
    /// Both record layouts still carry validated replicas of both coordinates.
    pub const fn changed_axis(&self) -> Option<SpatialUpdateAxis> {
        let discriminator = match self {
            Self::SpatialChange { discriminator, .. }
            | Self::SpatialAndAppearanceChange { discriminator, .. } => *discriminator,
            _ => return None,
        };
        match discriminator {
            0x03 => Some(SpatialUpdateAxis::Horizontal),
            0x05 => Some(SpatialUpdateAxis::Vertical),
            _ => None,
        }
    }

    /// Classify the two event-correlated opaque lengths without promoting
    /// either to a grammar. Known typed forms are `Uncorrelated`.
    pub const fn opaque_evidence(&self) -> OpaqueMapUpdateEvidence {
        match self {
            Self::Detach(_) => OpaqueMapUpdateEvidence::DetachSized,
            Self::WorldUpdate { raw, .. } if raw.len() == 105 => {
                OpaqueMapUpdateEvidence::ReinsertionSized
            }
            Self::Unknown { raw, .. } if raw.len() == 12 => OpaqueMapUpdateEvidence::DetachSized,
            Self::Unknown { raw, .. } if raw.len() == 105 => {
                OpaqueMapUpdateEvidence::ReinsertionSized
            }
            _ => OpaqueMapUpdateEvidence::Uncorrelated,
        }
    }
}

pub fn decode_map_update_payload_bounded(
    payload: &[u8],
    maximum: usize,
) -> Result<MapUpdatePayload<'_>, DecodeError> {
    if payload.len() > maximum {
        return Err(DecodeError::FrameTooLarge {
            declared: payload.len(),
            maximum,
        });
    }
    let discriminator = *payload
        .first()
        .ok_or(DecodeError::InvalidInitializationPacket)?;
    Ok(match classify_map_update(payload)? {
        MapUpdateForm::Initialization => {
            MapUpdatePayload::Initialization(decode_map_initialization_prefix(payload)?)
        }
        MapUpdateForm::AppearanceChange => MapUpdatePayload::AppearanceChange {
            fields: decode_appearance_reassignment_fields(payload)?,
            raw: payload,
        },
        MapUpdateForm::SpatialChange => {
            let coordinates = decode_spatial_update_coordinates(payload)?;
            if payload.len() == 77 {
                MapUpdatePayload::SpatialAndAppearanceChange {
                    discriminator,
                    coordinates,
                    appearance_id: u32::from_le_bytes(
                        payload[67..71].try_into().expect("length checked"),
                    ),
                    raw: payload,
                }
            } else {
                MapUpdatePayload::SpatialChange {
                    discriminator,
                    coordinates,
                    raw: payload,
                }
            }
        }
        MapUpdateForm::Detach => MapUpdatePayload::Detach(payload),
        MapUpdateForm::Reinsertion | MapUpdateForm::TurfRelocation => {
            MapUpdatePayload::WorldUpdate {
                update: Box::new(
                    decode_map_world_update_516_1687(
                        payload,
                        MapInternalValueCodecContext {
                            reference_width: LifecycleReferenceWidth::ExtendedU32,
                            maximum_depth: 32,
                            maximum_list_count: u16::MAX as usize,
                        },
                    )
                    .map_err(|_| DecodeError::InvalidInitializationPacket)?,
                ),
                raw: payload,
            }
        }
        MapUpdateForm::ContainerRelocation => MapUpdatePayload::ContainerRelocation {
            fields: decode_container_relocation_fields(payload)?,
            raw: payload,
        },
        MapUpdateForm::VisibilityChange => MapUpdatePayload::VisibilityChange {
            added: payload.len() == 25,
            raw: payload,
        },
        MapUpdateForm::AtomLifecycle => MapUpdatePayload::AtomLifecycle(
            decode_atom_lifecycle_payload_bounded(payload, maximum)?,
        ),
        MapUpdateForm::Unknown(_) => MapUpdatePayload::Unknown {
            discriminator,
            raw: payload,
        },
    })
}

pub fn encode_map_update_payload(value: MapUpdatePayload<'_>) -> Result<Vec<u8>, DecodeError> {
    match value {
        MapUpdatePayload::Initialization(prefix) => {
            Ok(encode_map_initialization_prefix_payload(prefix))
        }
        MapUpdatePayload::AppearanceChange { fields, raw } => {
            if decode_appearance_reassignment_fields(raw)? != fields {
                return Err(DecodeError::InvalidInitializationPacket);
            }
            Ok(raw.to_vec())
        }
        MapUpdatePayload::SpatialChange {
            discriminator,
            coordinates,
            raw,
        } => {
            if !matches!(discriminator, 0x03 | 0x05)
                || raw.first() != Some(&discriminator)
                || decode_spatial_update_coordinates(raw)? != coordinates
            {
                return Err(DecodeError::InvalidInitializationPacket);
            }
            Ok(raw.to_vec())
        }
        MapUpdatePayload::SpatialAndAppearanceChange {
            discriminator,
            coordinates,
            appearance_id,
            raw,
        } => {
            if !matches!(discriminator, 0x03 | 0x05)
                || raw.len() != 77
                || raw.first() != Some(&discriminator)
                || decode_spatial_update_coordinates(raw)? != coordinates
                || u32::from_le_bytes(raw[67..71].try_into().expect("length checked"))
                    != appearance_id
            {
                return Err(DecodeError::InvalidInitializationPacket);
            }
            Ok(raw.to_vec())
        }
        MapUpdatePayload::Detach(raw) => (raw == [0; 12])
            .then(|| raw.to_vec())
            .ok_or(DecodeError::InvalidInitializationPacket),
        MapUpdatePayload::WorldUpdate { update, raw } => {
            let context = MapInternalValueCodecContext {
                reference_width: LifecycleReferenceWidth::ExtendedU32,
                maximum_depth: 32,
                maximum_list_count: u16::MAX as usize,
            };
            (decode_map_world_update_516_1687(raw, context)
                .map_err(|_| DecodeError::InvalidInitializationPacket)?
                == *update)
                .then(|| raw.to_vec())
                .ok_or(DecodeError::InvalidInitializationPacket)
        }
        MapUpdatePayload::ContainerRelocation { fields, raw } => {
            (decode_container_relocation_fields(raw)? == fields)
                .then(|| raw.to_vec())
                .ok_or(DecodeError::InvalidInitializationPacket)
        }
        MapUpdatePayload::VisibilityChange { added, raw } => (raw.first() == Some(&1)
            && raw.len() == if added { 25 } else { 20 })
        .then(|| raw.to_vec())
        .ok_or(DecodeError::InvalidInitializationPacket),
        MapUpdatePayload::AtomLifecycle(value) => encode_atom_lifecycle_payload(value),
        MapUpdatePayload::Unknown { discriminator, raw } => {
            if raw.first() != Some(&discriminator)
                || !matches!(classify_map_update(raw)?, MapUpdateForm::Unknown(_))
            {
                return Err(DecodeError::InvalidInitializationPacket);
            }
            Ok(raw.to_vec())
        }
    }
}

/// A bounded, lossless structural view of `0x0008` lifecycle records.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AtomLifecyclePayload<'a> {
    Creation(AtomCreationBatch<'a>),
    Removal(AtomRemovalBatch<'a>),
    AppearanceChange {
        fields: AppearanceReassignmentFields,
        raw: &'a [u8],
    },
    SpatialChange {
        fields: ObjectSpatialUpdateFields,
        raw: &'a [u8],
    },
    DirectionChange {
        fields: DirectionUpdateFields,
        raw: &'a [u8],
    },
    CombinedChange {
        fields: CombinedObjectUpdateFields,
        raw: &'a [u8],
    },
    Unknown(&'a [u8]),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AtomLifecycleForm {
    Creation,
    Removal,
    AppearanceChange,
    SpatialChange,
    DirectionChange,
    CombinedChange,
    Unknown,
}

pub const ATOM_LIFECYCLE_FORMS_516_1687: [AtomLifecycleForm; 6] = [
    AtomLifecycleForm::Creation,
    AtomLifecycleForm::Removal,
    AtomLifecycleForm::AppearanceChange,
    AtomLifecycleForm::SpatialChange,
    AtomLifecycleForm::DirectionChange,
    AtomLifecycleForm::CombinedChange,
];

/// Result of tracing the pinned receiver beyond the six bounded grammars.
/// This is negative evidence, not a claim that future clients cannot add one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AdditionalAtomLifecycleGrammarEvidence {
    NoAdditionalReceiverBranchRecovered,
}

pub const ADDITIONAL_ATOM_LIFECYCLE_GRAMMAR_EVIDENCE_516_1687:
    AdditionalAtomLifecycleGrammarEvidence =
    AdditionalAtomLifecycleGrammarEvidence::NoAdditionalReceiverBranchRecovered;

/// Static topology of the pinned `0x0008` receiver at `0x1004a5c0`.
/// Individual record bodies use context-dependent object-reference readers,
/// so this deliberately describes control flow without inventing fixed sizes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AtomLifecycleReceiverTopology {
    pub header_reset_mask: u8,
    pub header_optional_u16_mask: u8,
    pub header_known_mask: u8,
    pub context_word_version_gate: u16,
    pub creation_absolute_coordinates_gate: u16,
    pub creation_explicit_scalar_gate: u16,
    pub counted_sections: u8,
    pub version_gated_sections: u8,
}

pub const ATOM_LIFECYCLE_RECEIVER_TOPOLOGY_516_1687: AtomLifecycleReceiverTopology =
    AtomLifecycleReceiverTopology {
        header_reset_mask: 0x01,
        header_optional_u16_mask: 0x06,
        header_known_mask: 0x07,
        context_word_version_gate: 0x01c0,
        creation_absolute_coordinates_gate: 0x01d0,
        creation_explicit_scalar_gate: 0x0200,
        counted_sections: 10,
        version_gated_sections: 2,
    };

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LifecycleHeader5161687 {
    pub raw_flags: u8,
    pub optional_word_02: Option<u16>,
    pub optional_word_04: Option<u16>,
}

impl LifecycleHeader5161687 {
    pub const fn resets_receiver_state(&self) -> bool {
        self.raw_flags & 0x01 != 0
    }
    pub const fn unknown_flags(&self) -> u8 {
        self.raw_flags & !0x07
    }
}

pub fn decode_lifecycle_header_516_1687(
    payload: &[u8],
) -> Result<(LifecycleHeader5161687, &[u8]), crate::codec::WireError> {
    let mut reader = crate::codec::WireReader::new(payload);
    let raw_flags = reader.read_u8()?;
    let optional_word_02 = if raw_flags & 0x02 != 0 {
        Some(reader.read_u16_le()?)
    } else {
        None
    };
    let optional_word_04 = if raw_flags & 0x04 != 0 {
        Some(reader.read_u16_le()?)
    } else {
        None
    };
    Ok((
        LifecycleHeader5161687 {
            raw_flags,
            optional_word_02,
            optional_word_04,
        },
        reader.remaining(),
    ))
}

pub fn encode_lifecycle_header_516_1687(
    value: &LifecycleHeader5161687,
) -> Result<Vec<u8>, crate::codec::WireError> {
    if (value.raw_flags & 0x02 != 0) != value.optional_word_02.is_some()
        || (value.raw_flags & 0x04 != 0) != value.optional_word_04.is_some()
    {
        return Err(crate::codec::WireError::InvalidValue {
            offset: 0,
            field: "lifecycle header optional words",
        });
    }
    let mut payload = vec![value.raw_flags];
    if let Some(word) = value.optional_word_02 {
        payload.extend_from_slice(&word.to_le_bytes());
    }
    if let Some(word) = value.optional_word_04 {
        payload.extend_from_slice(&word.to_le_bytes());
    }
    Ok(payload)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LifecycleSectionCoverage {
    pub ordinal: u8,
    pub bounded_decoder: bool,
    pub canonical_encoder: bool,
    pub state_projection: bool,
    pub dm_semantic_name_proven: bool,
}

pub const LIFECYCLE_SECTION_COVERAGE_516_1687: [LifecycleSectionCoverage; 10] = [
    LifecycleSectionCoverage {
        ordinal: 1,
        bounded_decoder: true,
        canonical_encoder: true,
        state_projection: true,
        dm_semantic_name_proven: true,
    },
    LifecycleSectionCoverage {
        ordinal: 2,
        bounded_decoder: true,
        canonical_encoder: true,
        state_projection: true,
        dm_semantic_name_proven: true,
    },
    LifecycleSectionCoverage {
        ordinal: 3,
        bounded_decoder: true,
        canonical_encoder: true,
        state_projection: true,
        dm_semantic_name_proven: false,
    },
    LifecycleSectionCoverage {
        ordinal: 4,
        bounded_decoder: true,
        canonical_encoder: true,
        state_projection: true,
        dm_semantic_name_proven: true,
    },
    LifecycleSectionCoverage {
        ordinal: 5,
        bounded_decoder: true,
        canonical_encoder: true,
        state_projection: true,
        dm_semantic_name_proven: true,
    },
    LifecycleSectionCoverage {
        ordinal: 6,
        bounded_decoder: true,
        canonical_encoder: true,
        state_projection: true,
        dm_semantic_name_proven: false,
    },
    LifecycleSectionCoverage {
        ordinal: 7,
        bounded_decoder: true,
        canonical_encoder: true,
        state_projection: true,
        dm_semantic_name_proven: false,
    },
    LifecycleSectionCoverage {
        ordinal: 8,
        bounded_decoder: true,
        canonical_encoder: true,
        state_projection: true,
        dm_semantic_name_proven: true,
    },
    LifecycleSectionCoverage {
        ordinal: 9,
        bounded_decoder: true,
        canonical_encoder: true,
        state_projection: true,
        dm_semantic_name_proven: false,
    },
    LifecycleSectionCoverage {
        ordinal: 10,
        bounded_decoder: true,
        canonical_encoder: true,
        state_projection: true,
        dm_semantic_name_proven: true,
    },
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LifecycleReferenceWidth {
    CompactU16,
    ExtendedU32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LifecycleSectionDescriptor {
    pub ordinal: u8,
    pub accepts_context_word: bool,
    pub secondary_reference: bool,
    pub fixed_u16_fields: u8,
    pub version_gate: Option<u16>,
    pub variable_tail: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LifecycleSectionSemantic {
    Removal,
    CreationOrSpatial,
    Unresolved,
    Direction,
    Appearance,
}

pub const LIFECYCLE_SECTION_SEMANTICS_516_1687: [LifecycleSectionSemantic; 10] = [
    LifecycleSectionSemantic::Removal,
    LifecycleSectionSemantic::CreationOrSpatial,
    LifecycleSectionSemantic::Unresolved,
    LifecycleSectionSemantic::Direction,
    LifecycleSectionSemantic::Appearance,
    LifecycleSectionSemantic::Unresolved,
    LifecycleSectionSemantic::Unresolved,
    LifecycleSectionSemantic::Unresolved,
    LifecycleSectionSemantic::Unresolved,
    LifecycleSectionSemantic::Unresolved,
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LifecycleReceiverEffect {
    Removal,
    CreationOrSpatial,
    DirectReferenceLink {
        field_offset: u16,
    },
    Direction,
    Appearance,
    PackedRectangleStore {
        callee: u32,
        field_offset: u16,
        checks_icon_cell_alignment: bool,
    },
    InterpolatedPosition {
        field_offset: u16,
    },
    TypedValueListReplacement,
    /// Length-delimited replacement of the receiver's rich visual-state object.
    VisualStateReplacement,
}

pub const LIFECYCLE_RECEIVER_EFFECTS_516_1687: [LifecycleReceiverEffect; 10] = [
    LifecycleReceiverEffect::Removal,
    LifecycleReceiverEffect::CreationOrSpatial,
    LifecycleReceiverEffect::DirectReferenceLink { field_offset: 0x64 },
    LifecycleReceiverEffect::Direction,
    LifecycleReceiverEffect::Appearance,
    LifecycleReceiverEffect::PackedRectangleStore {
        callee: 0x1007_aee0,
        field_offset: 0x10,
        checks_icon_cell_alignment: false,
    },
    LifecycleReceiverEffect::PackedRectangleStore {
        callee: 0x1007_af30,
        field_offset: 0x18,
        checks_icon_cell_alignment: true,
    },
    LifecycleReceiverEffect::InterpolatedPosition { field_offset: 0x20 },
    LifecycleReceiverEffect::TypedValueListReplacement,
    LifecycleReceiverEffect::VisualStateReplacement,
];

pub const LIFECYCLE_SECTION_DESCRIPTORS_516_1687: [LifecycleSectionDescriptor; 10] = [
    LifecycleSectionDescriptor {
        ordinal: 1,
        accepts_context_word: true,
        secondary_reference: false,
        fixed_u16_fields: 0,
        version_gate: None,
        variable_tail: false,
    },
    LifecycleSectionDescriptor {
        ordinal: 2,
        accepts_context_word: true,
        secondary_reference: false,
        fixed_u16_fields: 3,
        version_gate: None,
        variable_tail: false,
    },
    LifecycleSectionDescriptor {
        ordinal: 3,
        accepts_context_word: true,
        secondary_reference: true,
        fixed_u16_fields: 0,
        version_gate: None,
        variable_tail: false,
    },
    LifecycleSectionDescriptor {
        ordinal: 4,
        accepts_context_word: true,
        secondary_reference: false,
        fixed_u16_fields: 1,
        version_gate: None,
        variable_tail: false,
    },
    LifecycleSectionDescriptor {
        ordinal: 5,
        accepts_context_word: true,
        secondary_reference: true,
        fixed_u16_fields: 0,
        version_gate: None,
        variable_tail: false,
    },
    LifecycleSectionDescriptor {
        ordinal: 6,
        accepts_context_word: true,
        secondary_reference: false,
        fixed_u16_fields: 4,
        version_gate: None,
        variable_tail: false,
    },
    LifecycleSectionDescriptor {
        ordinal: 7,
        accepts_context_word: true,
        secondary_reference: false,
        fixed_u16_fields: 4,
        version_gate: None,
        variable_tail: false,
    },
    LifecycleSectionDescriptor {
        ordinal: 8,
        accepts_context_word: true,
        secondary_reference: false,
        fixed_u16_fields: 2,
        version_gate: None,
        variable_tail: false,
    },
    LifecycleSectionDescriptor {
        ordinal: 9,
        accepts_context_word: true,
        secondary_reference: false,
        fixed_u16_fields: 0,
        version_gate: Some(0x0200),
        variable_tail: true,
    },
    LifecycleSectionDescriptor {
        ordinal: 10,
        accepts_context_word: true,
        secondary_reference: false,
        fixed_u16_fields: 0,
        version_gate: Some(0x0202),
        variable_tail: true,
    },
];

pub const fn lifecycle_reference_width_bytes(width: LifecycleReferenceWidth) -> usize {
    match width {
        LifecycleReferenceWidth::CompactU16 => 2,
        LifecycleReferenceWidth::ExtendedU32 => 4,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LifecycleReferenceLink {
    pub target: u32,
}

pub fn decode_lifecycle_reference_link(
    payload: &[u8],
    width: LifecycleReferenceWidth,
) -> Result<LifecycleReferenceLink, crate::codec::WireError> {
    let mut reader = crate::codec::WireReader::new(payload);
    let target = match width {
        LifecycleReferenceWidth::CompactU16 => u32::from(reader.read_u16_le()?),
        LifecycleReferenceWidth::ExtendedU32 => reader.read_u32_le()?,
    };
    reader.finish()?;
    Ok(LifecycleReferenceLink { target })
}

pub fn encode_lifecycle_reference_link(
    value: LifecycleReferenceLink,
    width: LifecycleReferenceWidth,
) -> Result<Vec<u8>, crate::codec::WireError> {
    Ok(match width {
        LifecycleReferenceWidth::CompactU16 => u16::try_from(value.target)
            .map_err(|_| crate::codec::WireError::InvalidValue {
                offset: 0,
                field: "compact lifecycle reference link",
            })?
            .to_le_bytes()
            .to_vec(),
        LifecycleReferenceWidth::ExtendedU32 => value.target.to_le_bytes().to_vec(),
    })
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LifecycleReferenceLinkState {
    links: Vec<(u32, u32)>,
}

impl LifecycleReferenceLinkState {
    pub fn target(&self, source: u32) -> Option<u32> {
        self.links
            .iter()
            .find_map(|(candidate, target)| (*candidate == source).then_some(*target))
    }

    pub fn apply(
        &mut self,
        source: u32,
        link: LifecycleReferenceLink,
        live_references: &[u32],
    ) -> Result<(), crate::codec::WireError> {
        if !live_references.contains(&source) || !live_references.contains(&link.target) {
            return Err(crate::codec::WireError::InvalidValue {
                offset: 0,
                field: "lifecycle reference-link ownership",
            });
        }
        if let Some(existing) = self
            .links
            .iter_mut()
            .find(|(candidate, _)| *candidate == source)
        {
            existing.1 = link.target;
        } else {
            self.links.push((source, link.target));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LifecycleTypedValueEntry {
    pub tag: u8,
    pub value: u32,
}

/// Four 16-bit values consumed by lifecycle sections 6 and 7. Section 7
/// additionally tests these as an icon-cell rectangle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LifecyclePackedRectangle {
    pub x: i16,
    pub y: i16,
    pub width: u16,
    pub height: u16,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LifecycleRectangleState {
    pub section_6: Option<LifecyclePackedRectangle>,
    pub section_7: Option<LifecyclePackedRectangle>,
    pub section_7_icon_cell_aligned: Option<bool>,
}

impl LifecycleRectangleState {
    pub fn apply_section_6(&mut self, value: LifecyclePackedRectangle) {
        self.section_6 = Some(value);
    }

    pub fn apply_section_7(
        &mut self,
        value: LifecyclePackedRectangle,
        icon_width: u16,
        icon_height: u16,
    ) -> Result<(), crate::codec::WireError> {
        let aligned = value.is_icon_cell_aligned(icon_width, icon_height).ok_or(
            crate::codec::WireError::InvalidValue {
                offset: 0,
                field: "nonzero lifecycle icon dimensions",
            },
        )?;
        self.section_7 = Some(value);
        self.section_7_icon_cell_aligned = Some(aligned);
        Ok(())
    }
}

pub fn decode_lifecycle_packed_rectangle(
    payload: &[u8],
) -> Result<LifecyclePackedRectangle, crate::codec::WireError> {
    let mut reader = crate::codec::WireReader::new(payload);
    let value = LifecyclePackedRectangle {
        x: reader.read_i16_le()?,
        y: reader.read_i16_le()?,
        width: reader.read_u16_le()?,
        height: reader.read_u16_le()?,
    };
    reader.finish()?;
    Ok(value)
}

pub fn encode_lifecycle_packed_rectangle(value: LifecyclePackedRectangle) -> [u8; 8] {
    let mut payload = [0; 8];
    payload[0..2].copy_from_slice(&value.x.to_le_bytes());
    payload[2..4].copy_from_slice(&value.y.to_le_bytes());
    payload[4..6].copy_from_slice(&value.width.to_le_bytes());
    payload[6..8].copy_from_slice(&value.height.to_le_bytes());
    payload
}

impl LifecyclePackedRectangle {
    pub fn is_icon_cell_aligned(self, icon_width: u16, icon_height: u16) -> Option<bool> {
        if icon_width == 0 || icon_height == 0 {
            return None;
        }
        Some(
            i32::from(self.x).rem_euclid(i32::from(icon_width)) == 0
                && i32::from(self.y).rem_euclid(i32::from(icon_height)) == 0
                && self.width.is_multiple_of(icon_width)
                && self.height.is_multiple_of(icon_height),
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LifecycleInterpolationScalar {
    ReceiverDefault,
    ExplicitBits(u32),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LifecycleInterpolatedPosition {
    pub x: u16,
    pub y: u16,
    pub scalar: LifecycleInterpolationScalar,
}

pub fn decode_lifecycle_interpolated_position(
    payload: &[u8],
    protocol_revision: u16,
) -> Result<LifecycleInterpolatedPosition, crate::codec::WireError> {
    let mut reader = crate::codec::WireReader::new(payload);
    let x = reader.read_u16_le()?;
    let y = reader.read_u16_le()?;
    let scalar = if protocol_revision >= 0x0200 {
        LifecycleInterpolationScalar::ExplicitBits(reader.read_u32_le()?)
    } else {
        LifecycleInterpolationScalar::ReceiverDefault
    };
    reader.finish()?;
    Ok(LifecycleInterpolatedPosition { x, y, scalar })
}

pub fn encode_lifecycle_interpolated_position(
    value: LifecycleInterpolatedPosition,
    protocol_revision: u16,
) -> Result<Vec<u8>, crate::codec::WireError> {
    let mut payload = Vec::with_capacity(if protocol_revision >= 0x0200 { 8 } else { 4 });
    payload.extend_from_slice(&value.x.to_le_bytes());
    payload.extend_from_slice(&value.y.to_le_bytes());
    match (protocol_revision >= 0x0200, value.scalar) {
        (true, LifecycleInterpolationScalar::ExplicitBits(bits)) => {
            payload.extend_from_slice(&bits.to_le_bytes());
        }
        (false, LifecycleInterpolationScalar::ReceiverDefault) => {}
        _ => {
            return Err(crate::codec::WireError::InvalidValue {
                offset: 4,
                field: "section-8 interpolation scalar version branch",
            });
        }
    }
    Ok(payload)
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LifecycleInterpolatedPositionState {
    pub current: [u16; 2],
    pub previous: [u16; 2],
    pub scalar_bits: u32,
    pub render_offset: [f32; 2],
}

impl LifecycleInterpolatedPositionState {
    pub fn apply(
        &mut self,
        update: LifecycleInterpolatedPosition,
        receiver_default_bits: u32,
        preserve_visual_position: bool,
    ) {
        self.previous = self.current;
        if preserve_visual_position {
            self.render_offset[0] += f32::from(self.current[0]) - f32::from(update.x);
            self.render_offset[1] += f32::from(self.current[1]) - f32::from(update.y);
        }
        self.current = [update.x, update.y];
        self.scalar_bits = match update.scalar {
            LifecycleInterpolationScalar::ReceiverDefault => receiver_default_bits,
            LifecycleInterpolationScalar::ExplicitBits(bits) => bits,
        };
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LifecycleVisualScalarEncoding {
    LegacyU16,
    Float32,
}

/// Proven self-delimiting prefix of a section-10 visual-state mutation.
/// Property records use a separate tagged grammar and remain lossless here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LifecycleVisualStateBlock {
    pub scalar_0c: u16,
    pub scalar_0e: u16,
    pub scalar_14: u16,
    pub scalar_10_bits: u32,
    pub fixed_words: [u32; 9],
    pub matrix_values: Vec<u32>,
    pub gradient_stops: Vec<[u32; 2]>,
    pub gradient_flags: Option<[u8; 2]>,
    pub property_tail: Vec<u8>,
}

pub const PINNED_LIFECYCLE_VISUAL_SCALAR_ENCODING_516_1687: LifecycleVisualScalarEncoding =
    LifecycleVisualScalarEncoding::Float32;

pub fn decode_lifecycle_visual_state_block(
    payload: &[u8],
    scalar_encoding: LifecycleVisualScalarEncoding,
    maximum_body_len: usize,
) -> Result<LifecycleVisualStateBlock, crate::codec::WireError> {
    let mut outer = crate::codec::WireReader::new(payload);
    let body_len = usize::from(outer.read_u16_le()?);
    if body_len > maximum_body_len {
        return Err(crate::codec::WireError::LengthLimit {
            length: body_len,
            maximum: maximum_body_len,
        });
    }
    let body = outer.read_slice(body_len)?;
    let mut reader = crate::codec::WireReader::new(body);
    let scalar_0c = reader.read_u16_le()?;
    let scalar_0e = reader.read_u16_le()?;
    let scalar_14 = reader.read_u16_le()?;
    let scalar_10_bits = match scalar_encoding {
        LifecycleVisualScalarEncoding::LegacyU16 => u32::from(reader.read_u16_le()?),
        LifecycleVisualScalarEncoding::Float32 => reader.read_u32_le()?,
    };
    let mut fixed_words = [0; 9];
    for word in &mut fixed_words {
        *word = reader.read_u32_le()?;
    }
    let matrix_count = usize::from(reader.read_u8()?);
    let mut matrix_values = Vec::with_capacity(matrix_count);
    for _ in 0..matrix_count {
        matrix_values.push(reader.read_u32_le()?);
    }
    let gradient_count = usize::from(reader.read_u16_le()?);
    let needed = gradient_count
        .checked_mul(8)
        .and_then(|n| n.checked_add(usize::from(gradient_count != 0) * 2))
        .ok_or(crate::codec::WireError::LengthOverflow {
            length: gradient_count,
            field: "section-10 gradient byte count",
        })?;
    if needed > reader.remaining_len() {
        return Err(crate::codec::WireError::UnexpectedEof {
            offset: reader.position(),
            needed,
            remaining: reader.remaining_len(),
        });
    }
    let mut gradient_stops = Vec::with_capacity(gradient_count);
    for _ in 0..gradient_count {
        gradient_stops.push([reader.read_u32_le()?, reader.read_u32_le()?]);
    }
    let gradient_flags = if gradient_count == 0 {
        None
    } else {
        Some(reader.read_array()?)
    };
    reader.finish()?;
    let property_tail = outer.remaining().to_vec();
    Ok(LifecycleVisualStateBlock {
        scalar_0c,
        scalar_0e,
        scalar_14,
        scalar_10_bits,
        fixed_words,
        matrix_values,
        gradient_stops,
        gradient_flags,
        property_tail,
    })
}

pub fn encode_lifecycle_visual_state_block(
    block: &LifecycleVisualStateBlock,
    scalar_encoding: LifecycleVisualScalarEncoding,
) -> Result<Vec<u8>, crate::codec::WireError> {
    if block.matrix_values.len() > usize::from(u8::MAX) {
        return Err(crate::codec::WireError::LengthOverflow {
            length: block.matrix_values.len(),
            field: "section-10 matrix u8 count",
        });
    }
    if block.gradient_stops.len() > usize::from(u16::MAX) {
        return Err(crate::codec::WireError::LengthOverflow {
            length: block.gradient_stops.len(),
            field: "section-10 gradient u16 count",
        });
    }
    if block.gradient_flags.is_some() == block.gradient_stops.is_empty() {
        return Err(crate::codec::WireError::InvalidValue {
            offset: 0,
            field: "section-10 gradient flags presence",
        });
    }
    let mut body = Vec::new();
    body.extend_from_slice(&block.scalar_0c.to_le_bytes());
    body.extend_from_slice(&block.scalar_0e.to_le_bytes());
    body.extend_from_slice(&block.scalar_14.to_le_bytes());
    match scalar_encoding {
        LifecycleVisualScalarEncoding::LegacyU16 => {
            let value = u16::try_from(block.scalar_10_bits).map_err(|_| {
                crate::codec::WireError::InvalidValue {
                    offset: 6,
                    field: "legacy section-10 scalar",
                }
            })?;
            body.extend_from_slice(&value.to_le_bytes());
        }
        LifecycleVisualScalarEncoding::Float32 => {
            body.extend_from_slice(&block.scalar_10_bits.to_le_bytes())
        }
    }
    for word in block.fixed_words {
        body.extend_from_slice(&word.to_le_bytes());
    }
    body.push(block.matrix_values.len() as u8);
    for value in &block.matrix_values {
        body.extend_from_slice(&value.to_le_bytes());
    }
    body.extend_from_slice(&(block.gradient_stops.len() as u16).to_le_bytes());
    for stop in &block.gradient_stops {
        body.extend_from_slice(&stop[0].to_le_bytes());
        body.extend_from_slice(&stop[1].to_le_bytes());
    }
    if let Some(flags) = block.gradient_flags {
        body.extend_from_slice(&flags);
    }
    let body_len =
        u16::try_from(body.len()).map_err(|_| crate::codec::WireError::LengthOverflow {
            length: body.len(),
            field: "section-10 body u16 length",
        })?;
    let mut payload = Vec::with_capacity(body.len() + 2);
    payload.extend_from_slice(&body_len.to_le_bytes());
    payload.extend_from_slice(&body);
    payload.extend_from_slice(&block.property_tail);
    Ok(payload)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LifecycleParticleValue {
    Null,
    ScalarPair {
        tag: u8,
        metadata: u8,
        id: u16,
        first: u32,
        second: Option<u32>,
    },
    VectorPair {
        tag: u8,
        metadata: u8,
        first: [u32; 3],
        second: Option<[u32; 3]>,
    },
    MatrixPair {
        tag: u8,
        metadata: u8,
        first: Vec<u32>,
        second: Option<Vec<u32>>,
    },
    Binary {
        tag: u8,
        metadata: u8,
        id: u16,
        left: Box<Self>,
        right: Box<Self>,
    },
    FloatPairs {
        tag: u8,
        metadata: u8,
        values: Vec<[u32; 2]>,
    },
    TransformPairs {
        tag: u8,
        metadata: u8,
        values: Vec<[u32; 2]>,
    },
    Unknown {
        tag: u8,
        metadata: u8,
        raw: Vec<u8>,
    },
}

pub const DEFAULT_MAX_LIFECYCLE_PARTICLE_VALUE_DEPTH: usize = 32;
pub const DEFAULT_MAX_LIFECYCLE_PARTICLE_VALUE_COUNT: usize = 8192;

fn decode_particle_value_reader(
    reader: &mut crate::codec::WireReader<'_>,
    depth: usize,
    maximum_depth: usize,
    maximum_count: usize,
) -> Result<LifecycleParticleValue, crate::codec::WireError> {
    if depth > maximum_depth {
        return Err(crate::codec::WireError::LengthLimit {
            length: depth,
            maximum: maximum_depth,
        });
    }
    let tag = reader.read_u8()?;
    if tag == 0xff {
        return Ok(LifecycleParticleValue::Null);
    }
    let body_len = usize::from(reader.read_u16_le()?);
    let bytes = reader.read_slice(body_len)?;
    let mut body = crate::codec::WireReader::new(bytes);
    let metadata = body.read_u8()?;
    let abbreviated = tag & 0x80 != 0;
    let value = match tag & 0x7f {
        0 | 2 => LifecycleParticleValue::ScalarPair {
            tag,
            metadata,
            id: body.read_u16_le()?,
            first: body.read_u32_le()?,
            second: if abbreviated {
                None
            } else {
                Some(body.read_u32_le()?)
            },
        },
        1 | 33 => {
            let mut first = [0; 3];
            for v in &mut first {
                *v = body.read_u32_le()?;
            }
            let second = if abbreviated {
                None
            } else {
                let mut v = [0; 3];
                for x in &mut v {
                    *x = body.read_u32_le()?;
                }
                Some(v)
            };
            LifecycleParticleValue::VectorPair {
                tag,
                metadata,
                first,
                second,
            }
        }
        3 => {
            let mut first = Vec::with_capacity(20);
            for _ in 0..20 {
                first.push(body.read_u32_le()?);
            }
            let second = if abbreviated {
                None
            } else {
                let mut v = Vec::with_capacity(20);
                for _ in 0..20 {
                    v.push(body.read_u32_le()?);
                }
                Some(v)
            };
            LifecycleParticleValue::MatrixPair {
                tag,
                metadata,
                first,
                second,
            }
        }
        4 => LifecycleParticleValue::Binary {
            tag,
            metadata,
            id: body.read_u16_le()?,
            left: Box::new(decode_particle_value_reader(
                &mut body,
                depth + 1,
                maximum_depth,
                maximum_count,
            )?),
            right: Box::new(decode_particle_value_reader(
                &mut body,
                depth + 1,
                maximum_depth,
                maximum_count,
            )?),
        },
        kind @ (5 | 6) => {
            let count = usize::from(body.read_u16_le()?);
            if count > maximum_count {
                return Err(crate::codec::WireError::LengthLimit {
                    length: count,
                    maximum: maximum_count,
                });
            }
            let mut values = Vec::with_capacity(count);
            for _ in 0..count {
                values.push([body.read_u32_le()?, body.read_u32_le()?]);
            }
            if kind == 5 {
                LifecycleParticleValue::FloatPairs {
                    tag,
                    metadata,
                    values,
                }
            } else {
                LifecycleParticleValue::TransformPairs {
                    tag,
                    metadata,
                    values,
                }
            }
        }
        _ => LifecycleParticleValue::Unknown {
            tag,
            metadata,
            raw: body.remaining().to_vec(),
        },
    };
    if !matches!(value, LifecycleParticleValue::Unknown { .. }) {
        body.finish()?;
    }
    Ok(value)
}

pub fn decode_lifecycle_particle_value(
    payload: &[u8],
    maximum_depth: usize,
    maximum_count: usize,
) -> Result<LifecycleParticleValue, crate::codec::WireError> {
    let mut reader = crate::codec::WireReader::new(payload);
    let value = decode_particle_value_reader(&mut reader, 0, maximum_depth, maximum_count)?;
    reader.finish()?;
    Ok(value)
}

fn encode_particle_value_into(
    value: &LifecycleParticleValue,
    output: &mut Vec<u8>,
    depth: usize,
    maximum_depth: usize,
) -> Result<(), crate::codec::WireError> {
    if depth > maximum_depth {
        return Err(crate::codec::WireError::LengthLimit {
            length: depth,
            maximum: maximum_depth,
        });
    }
    if matches!(value, LifecycleParticleValue::Null) {
        output.push(0xff);
        return Ok(());
    }
    let (tag, metadata) = match value {
        LifecycleParticleValue::Null => unreachable!(),
        LifecycleParticleValue::ScalarPair { tag, metadata, .. }
        | LifecycleParticleValue::VectorPair { tag, metadata, .. }
        | LifecycleParticleValue::MatrixPair { tag, metadata, .. }
        | LifecycleParticleValue::Binary { tag, metadata, .. }
        | LifecycleParticleValue::FloatPairs { tag, metadata, .. }
        | LifecycleParticleValue::TransformPairs { tag, metadata, .. }
        | LifecycleParticleValue::Unknown { tag, metadata, .. } => (*tag, *metadata),
    };
    let valid_tag_shape = match value {
        LifecycleParticleValue::ScalarPair { second, .. } => {
            matches!(tag & 0x7f, 0 | 2) && (tag & 0x80 != 0) == second.is_none()
        }
        LifecycleParticleValue::VectorPair { second, .. } => {
            matches!(tag & 0x7f, 1 | 33) && (tag & 0x80 != 0) == second.is_none()
        }
        LifecycleParticleValue::MatrixPair { second, .. } => {
            tag & 0x7f == 3 && (tag & 0x80 != 0) == second.is_none()
        }
        LifecycleParticleValue::Binary { .. } => tag & 0x7f == 4,
        LifecycleParticleValue::FloatPairs { .. } => tag & 0x7f == 5,
        LifecycleParticleValue::TransformPairs { .. } => tag & 0x7f == 6,
        LifecycleParticleValue::Unknown { .. } => !matches!(tag & 0x7f, 0..=6 | 33),
        LifecycleParticleValue::Null => unreachable!(),
    };
    if !valid_tag_shape {
        return Err(crate::codec::WireError::InvalidValue {
            offset: output.len(),
            field: "particle value tag/shape",
        });
    }
    let mut body = vec![metadata];
    match value {
        LifecycleParticleValue::ScalarPair {
            id, first, second, ..
        } => {
            body.extend_from_slice(&id.to_le_bytes());
            body.extend_from_slice(&first.to_le_bytes());
            if let Some(v) = second {
                body.extend_from_slice(&v.to_le_bytes());
            }
        }
        LifecycleParticleValue::VectorPair { first, second, .. } => {
            for v in first {
                body.extend_from_slice(&v.to_le_bytes());
            }
            if let Some(values) = second {
                for v in values {
                    body.extend_from_slice(&v.to_le_bytes());
                }
            }
        }
        LifecycleParticleValue::MatrixPair { first, second, .. } => {
            if first.len() != 20 || second.as_ref().is_some_and(|v| v.len() != 20) {
                return Err(crate::codec::WireError::InvalidValue {
                    offset: 0,
                    field: "particle matrix width",
                });
            }
            for v in first {
                body.extend_from_slice(&v.to_le_bytes());
            }
            if let Some(values) = second {
                for v in values {
                    body.extend_from_slice(&v.to_le_bytes());
                }
            }
        }
        LifecycleParticleValue::Binary {
            id, left, right, ..
        } => {
            body.extend_from_slice(&id.to_le_bytes());
            encode_particle_value_into(left, &mut body, depth + 1, maximum_depth)?;
            encode_particle_value_into(right, &mut body, depth + 1, maximum_depth)?;
        }
        LifecycleParticleValue::FloatPairs { values, .. }
        | LifecycleParticleValue::TransformPairs { values, .. } => {
            let count = u16::try_from(values.len()).map_err(|_| {
                crate::codec::WireError::LengthOverflow {
                    length: values.len(),
                    field: "particle value u16 count",
                }
            })?;
            body.extend_from_slice(&count.to_le_bytes());
            for pair in values {
                body.extend_from_slice(&pair[0].to_le_bytes());
                body.extend_from_slice(&pair[1].to_le_bytes());
            }
        }
        LifecycleParticleValue::Unknown { raw, .. } => body.extend_from_slice(raw),
        LifecycleParticleValue::Null => unreachable!(),
    }
    let length =
        u16::try_from(body.len()).map_err(|_| crate::codec::WireError::LengthOverflow {
            length: body.len(),
            field: "particle value u16 length",
        })?;
    output.push(tag);
    output.extend_from_slice(&length.to_le_bytes());
    output.extend_from_slice(&body);
    Ok(())
}

pub fn encode_lifecycle_particle_value(
    value: &LifecycleParticleValue,
    maximum_depth: usize,
) -> Result<Vec<u8>, crate::codec::WireError> {
    let mut output = Vec::new();
    encode_particle_value_into(value, &mut output, 0, maximum_depth)?;
    Ok(output)
}

pub const LIFECYCLE_PARTICLE_PROPERTY_CODES_516_1687: [u16; 16] = [
    0x002b, 0x002c, 0x00f2, 0x0131, 0x0145, 0x0146, 0x0147, 0x0148, 0x014a, 0x014b, 0x014c, 0x014d,
    0x014e, 0x014f, 0x0159, 0x015a,
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LifecycleParticleProperty {
    Known {
        code: u16,
        value: LifecycleParticleValue,
    },
    Unknown {
        code: u16,
        marker: u8,
        raw: Vec<u8>,
    },
}

pub fn decode_lifecycle_particle_properties(
    payload: &[u8],
    maximum_depth: usize,
    maximum_count: usize,
) -> Result<Vec<LifecycleParticleProperty>, crate::codec::WireError> {
    let mut reader = crate::codec::WireReader::new(payload);
    let mut properties = Vec::new();
    while !reader.is_empty() {
        let code = reader.read_u16_le()?;
        if code == 0 {
            reader.finish()?;
            return Ok(properties);
        }
        if LIFECYCLE_PARTICLE_PROPERTY_CODES_516_1687.contains(&code) {
            let value = decode_particle_value_reader(&mut reader, 0, maximum_depth, maximum_count)?;
            properties.push(LifecycleParticleProperty::Known { code, value });
        } else {
            let marker = reader.read_u8()?;
            let raw = if marker == 0xff {
                Vec::new()
            } else {
                let length = usize::from(reader.read_u16_le()?);
                reader.read_slice(length)?.to_vec()
            };
            properties.push(LifecycleParticleProperty::Unknown { code, marker, raw });
        }
    }
    Ok(properties)
}

pub fn encode_lifecycle_particle_properties(
    properties: &[LifecycleParticleProperty],
    maximum_depth: usize,
) -> Result<Vec<u8>, crate::codec::WireError> {
    let mut output = Vec::new();
    for property in properties {
        match property {
            LifecycleParticleProperty::Known { code, value } => {
                if !LIFECYCLE_PARTICLE_PROPERTY_CODES_516_1687.contains(code) {
                    return Err(crate::codec::WireError::InvalidValue {
                        offset: output.len(),
                        field: "known particle property code",
                    });
                }
                output.extend_from_slice(&code.to_le_bytes());
                encode_particle_value_into(value, &mut output, 0, maximum_depth)?;
            }
            LifecycleParticleProperty::Unknown { code, marker, raw } => {
                if *code == 0
                    || LIFECYCLE_PARTICLE_PROPERTY_CODES_516_1687.contains(code)
                    || (*marker == 0xff && !raw.is_empty())
                {
                    return Err(crate::codec::WireError::InvalidValue {
                        offset: output.len(),
                        field: "unknown particle property shape",
                    });
                }
                output.extend_from_slice(&code.to_le_bytes());
                output.push(*marker);
                if *marker != 0xff {
                    let length = u16::try_from(raw.len()).map_err(|_| {
                        crate::codec::WireError::LengthOverflow {
                            length: raw.len(),
                            field: "unknown particle property u16 length",
                        }
                    })?;
                    output.extend_from_slice(&length.to_le_bytes());
                    output.extend_from_slice(raw);
                }
            }
        }
    }
    output.extend_from_slice(&0u16.to_le_bytes());
    Ok(output)
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LifecycleParticlePropertyState {
    properties: Vec<(u16, LifecycleParticleValue)>,
}

impl LifecycleParticlePropertyState {
    pub fn value(&self, code: u16) -> Option<&LifecycleParticleValue> {
        self.properties
            .iter()
            .find_map(|(candidate, value)| (*candidate == code).then_some(value))
    }
    pub fn apply(&mut self, updates: &[LifecycleParticleProperty]) {
        for update in updates {
            if let LifecycleParticleProperty::Known { code, value } = update {
                if let Some(existing) = self
                    .properties
                    .iter_mut()
                    .find(|(candidate, _)| candidate == code)
                {
                    existing.1 = value.clone();
                } else {
                    self.properties.push((*code, value.clone()));
                }
            }
        }
    }
}

pub fn decode_lifecycle_typed_value_list(
    payload: &[u8],
) -> Result<Vec<LifecycleTypedValueEntry>, DecodeError> {
    if payload.len() < 2 {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    let count = usize::from(u16::from_le_bytes([payload[0], payload[1]]));
    if payload.len() != 2 + count * 5 {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    Ok(payload[2..]
        .chunks_exact(5)
        .map(|entry| LifecycleTypedValueEntry {
            tag: entry[0],
            value: u32::from_le_bytes(entry[1..5].try_into().expect("chunk length")),
        })
        .collect())
}

pub fn encode_lifecycle_typed_value_list(
    entries: &[LifecycleTypedValueEntry],
) -> Result<Vec<u8>, DecodeError> {
    let count =
        u16::try_from(entries.len()).map_err(|_| DecodeError::InvalidInitializationPacket)?;
    let mut payload = Vec::with_capacity(2 + entries.len() * 5);
    payload.extend_from_slice(&count.to_le_bytes());
    for entry in entries {
        payload.push(entry.tag);
        payload.extend_from_slice(&entry.value.to_le_bytes());
    }
    Ok(payload)
}

/// Connection-specific parameters required to walk the mixed `0x0008`
/// lifecycle grammar. These are receiver state, not packet fields.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LifecycleMixedCodecContext {
    pub protocol_revision: u16,
    pub primary_reference_width: LifecycleReferenceWidth,
    pub secondary_reference_width: LifecycleReferenceWidth,
    /// Receiver origin used by the pre-0x01d0 section-2 delta representation.
    pub legacy_section_2_origin: [u16; 2],
    pub maximum_particle_depth: usize,
    pub maximum_particle_value_count: usize,
    pub maximum_visual_body_len: usize,
}

impl LifecycleMixedCodecContext {
    pub const PINNED_516_1687: Self = Self {
        protocol_revision: 0x0202,
        primary_reference_width: LifecycleReferenceWidth::ExtendedU32,
        secondary_reference_width: LifecycleReferenceWidth::ExtendedU32,
        legacy_section_2_origin: [0, 0],
        maximum_particle_depth: DEFAULT_MAX_LIFECYCLE_PARTICLE_VALUE_DEPTH,
        maximum_particle_value_count: DEFAULT_MAX_LIFECYCLE_PARTICLE_VALUE_COUNT,
        maximum_visual_body_len: u16::MAX as usize,
    };
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LifecycleMixedRecord<T> {
    pub primary: u32,
    pub context: Option<u16>,
    pub value: T,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LifecycleSection2Coordinates {
    LegacyDelta { delta_x: i8, delta_y: i8 },
    Absolute { x: u16, y: u16, scalar: Option<u16> },
}

impl LifecycleSection2Coordinates {
    pub fn resolved(self, origin: [u16; 2]) -> Option<[u16; 2]> {
        match self {
            Self::LegacyDelta { delta_x, delta_y } => Some([
                i32::from(origin[0])
                    .checked_add(i32::from(delta_x))?
                    .try_into()
                    .ok()?,
                i32::from(origin[1])
                    .checked_add(i32::from(delta_y))?
                    .try_into()
                    .ok()?,
            ]),
            Self::Absolute { x, y, .. } => Some([x, y]),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LifecycleReferencePair {
    pub secondary: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LifecycleMixedPacket {
    pub header: LifecycleHeader5161687,
    pub section_1: Vec<LifecycleMixedRecord<()>>,
    pub section_2: Vec<LifecycleMixedRecord<LifecycleSection2Coordinates>>,
    pub section_3: Vec<LifecycleMixedRecord<LifecycleReferencePair>>,
    /// Direction: one byte. DreamDaemon 516.1687 sends `u8` here in `0x0008` exactly as in
    /// `0x0007` (`captures/headless-net-scene-516.1687`, every creation and turn record).
    pub section_4: Vec<LifecycleMixedRecord<u8>>,
    pub section_5: Vec<LifecycleMixedRecord<LifecycleReferencePair>>,
    pub section_6: Vec<LifecycleMixedRecord<LifecyclePackedRectangle>>,
    pub section_7: Vec<LifecycleMixedRecord<LifecyclePackedRectangle>>,
    pub section_8: Vec<LifecycleMixedRecord<LifecycleInterpolatedPosition>>,
    pub section_9: Vec<LifecycleMixedRecord<Vec<LifecycleTypedValueEntry>>>,
    /// The receiver accepts zero or one terminal visual-state replacement.
    pub section_10: Option<LifecycleMixedRecord<LifecycleVisualStateBlock>>,
    /// The one state byte DreamDaemon writes after an empty section 10 (always `0x00` in the
    /// scene captures); absent when section 10 carries a record, which owns the remainder.
    pub trailing_state: Option<u8>,
}

fn read_lifecycle_reference(
    reader: &mut crate::codec::WireReader<'_>,
    width: LifecycleReferenceWidth,
) -> Result<u32, crate::codec::WireError> {
    Ok(match width {
        LifecycleReferenceWidth::CompactU16 => u32::from(reader.read_u16_le()?),
        LifecycleReferenceWidth::ExtendedU32 => reader.read_u32_le()?,
    })
}

fn read_mixed_record_prefix(
    reader: &mut crate::codec::WireReader<'_>,
    context: LifecycleMixedCodecContext,
    unconditional_context: bool,
) -> Result<(u32, Option<u16>), crate::codec::WireError> {
    let primary = read_lifecycle_reference(reader, context.primary_reference_width)?;
    let has_context = unconditional_context || context.protocol_revision >= 0x01c0;
    Ok((
        primary,
        has_context.then(|| reader.read_u16_le()).transpose()?,
    ))
}

fn read_count(reader: &mut crate::codec::WireReader<'_>) -> Result<usize, crate::codec::WireError> {
    Ok(usize::from(reader.read_u8()?))
}

/// Decode the canonical owned ten-section lifecycle packet. Every count is
/// consumed in receiver order; section 10 is terminal because its property
/// stream extends to the end of the packet.
pub fn decode_lifecycle_mixed_packet(
    payload: &[u8],
    context: LifecycleMixedCodecContext,
) -> Result<LifecycleMixedPacket, crate::codec::WireError> {
    let (header, body) = decode_lifecycle_header_516_1687(payload)?;
    if header.unknown_flags() != 0 {
        return Err(crate::codec::WireError::InvalidValue {
            offset: 0,
            field: "mixed lifecycle header flags",
        });
    }
    let mut r = crate::codec::WireReader::new(body);
    macro_rules! records {
        ($unconditional:expr, $body:expr) => {{
            let count = read_count(&mut r)?;
            let mut values = Vec::with_capacity(count);
            for _ in 0..count {
                let (primary, record_context) =
                    read_mixed_record_prefix(&mut r, context, $unconditional)?;
                let value = $body;
                values.push(LifecycleMixedRecord {
                    primary,
                    context: record_context,
                    value,
                });
            }
            values
        }};
    }
    let section_1 = records!(false, ());
    let section_2 = records!(false, {
        if context.protocol_revision < 0x01d0 {
            LifecycleSection2Coordinates::LegacyDelta {
                delta_x: r.read_u8()? as i8,
                delta_y: r.read_u8()? as i8,
            }
        } else {
            LifecycleSection2Coordinates::Absolute {
                x: r.read_u16_le()?,
                y: r.read_u16_le()?,
                scalar: (context.protocol_revision >= 0x0200)
                    .then(|| r.read_u16_le())
                    .transpose()?,
            }
        }
    });
    let section_3 = records!(
        false,
        LifecycleReferencePair {
            secondary: read_lifecycle_reference(&mut r, context.secondary_reference_width)?,
        }
    );
    let section_4 = records!(false, r.read_u8()?);
    let section_5 = records!(
        false,
        LifecycleReferencePair {
            secondary: read_lifecycle_reference(&mut r, context.secondary_reference_width)?,
        }
    );
    let section_6 = records!(
        false,
        LifecyclePackedRectangle {
            x: r.read_i16_le()?,
            y: r.read_i16_le()?,
            width: r.read_u16_le()?,
            height: r.read_u16_le()?,
        }
    );
    let section_7 = records!(
        false,
        LifecyclePackedRectangle {
            x: r.read_i16_le()?,
            y: r.read_i16_le()?,
            width: r.read_u16_le()?,
            height: r.read_u16_le()?,
        }
    );
    let section_8 = records!(
        false,
        LifecycleInterpolatedPosition {
            x: r.read_u16_le()?,
            y: r.read_u16_le()?,
            scalar: if context.protocol_revision >= 0x0200 {
                LifecycleInterpolationScalar::ExplicitBits(r.read_u32_le()?)
            } else {
                LifecycleInterpolationScalar::ReceiverDefault
            },
        }
    );
    let section_9 = if context.protocol_revision >= 0x0200 {
        records!(true, {
            let count = usize::from(r.read_u16_le()?);
            let mut entries = Vec::with_capacity(count);
            for _ in 0..count {
                entries.push(LifecycleTypedValueEntry {
                    tag: r.read_u8()?,
                    value: r.read_u32_le()?,
                });
            }
            entries
        })
    } else {
        Vec::new()
    };
    let section_10 = if context.protocol_revision >= 0x0202 {
        let count_offset = r.position();
        let count = read_count(&mut r)?;
        if count > 1 {
            return Err(crate::codec::WireError::InvalidValue {
                offset: count_offset,
                field: "section-10 terminal count",
            });
        }
        if count == 1 {
            let (primary, record_context) = read_mixed_record_prefix(&mut r, context, true)?;
            let value = decode_lifecycle_visual_state_block(
                r.remaining(),
                if context.protocol_revision >= 0x0200 {
                    LifecycleVisualScalarEncoding::Float32
                } else {
                    LifecycleVisualScalarEncoding::LegacyU16
                },
                context.maximum_visual_body_len,
            )?;
            decode_lifecycle_particle_properties(
                &value.property_tail,
                context.maximum_particle_depth,
                context.maximum_particle_value_count,
            )?;
            // The visual decoder owns the complete terminal remainder, including properties.
            let remaining = r.remaining_len();
            r.read_slice(remaining)?;
            Some(LifecycleMixedRecord {
                primary,
                context: record_context,
                value,
            })
        } else {
            None
        }
    } else {
        None
    };
    let trailing_state = if section_10.is_none() && r.remaining_len() == 1 {
        Some(r.read_u8()?)
    } else {
        None
    };
    r.finish()?;
    Ok(LifecycleMixedPacket {
        header,
        section_1,
        section_2,
        section_3,
        section_4,
        section_5,
        section_6,
        section_7,
        section_8,
        section_9,
        section_10,
        trailing_state,
    })
}

fn push_reference(
    out: &mut Vec<u8>,
    value: u32,
    width: LifecycleReferenceWidth,
) -> Result<(), crate::codec::WireError> {
    match width {
        LifecycleReferenceWidth::CompactU16 => out.extend_from_slice(
            &u16::try_from(value)
                .map_err(|_| crate::codec::WireError::InvalidValue {
                    offset: out.len(),
                    field: "compact mixed lifecycle reference",
                })?
                .to_le_bytes(),
        ),
        LifecycleReferenceWidth::ExtendedU32 => out.extend_from_slice(&value.to_le_bytes()),
    }
    Ok(())
}

fn push_record_prefix<T>(
    out: &mut Vec<u8>,
    record: &LifecycleMixedRecord<T>,
    context: LifecycleMixedCodecContext,
    unconditional: bool,
) -> Result<(), crate::codec::WireError> {
    push_reference(out, record.primary, context.primary_reference_width)?;
    let expected = unconditional || context.protocol_revision >= 0x01c0;
    if record.context.is_some() != expected {
        return Err(crate::codec::WireError::InvalidValue {
            offset: out.len(),
            field: "mixed lifecycle record context presence",
        });
    }
    if let Some(value) = record.context {
        out.extend_from_slice(&value.to_le_bytes());
    }
    Ok(())
}

fn push_count(
    out: &mut Vec<u8>,
    count: usize,
    field: &'static str,
) -> Result<(), crate::codec::WireError> {
    out.push(
        u8::try_from(count).map_err(|_| crate::codec::WireError::LengthOverflow {
            length: count,
            field,
        })?,
    );
    Ok(())
}

pub fn encode_lifecycle_mixed_packet(
    packet: &LifecycleMixedPacket,
    context: LifecycleMixedCodecContext,
) -> Result<Vec<u8>, crate::codec::WireError> {
    let mut out = encode_lifecycle_header_516_1687(&packet.header)?;
    macro_rules! section {
        ($values:expr, $unconditional:expr, $record:ident, $body:block) => {{
            push_count(&mut out, $values.len(), "mixed lifecycle section u8 count")?;
            for $record in $values {
                push_record_prefix(&mut out, $record, context, $unconditional)?;
                $body
            }
        }};
    }
    section!(&packet.section_1, false, record, {});
    section!(&packet.section_2, false, record, {
        match record.value {
            LifecycleSection2Coordinates::LegacyDelta { delta_x, delta_y }
                if context.protocol_revision < 0x01d0 =>
            {
                out.extend_from_slice(&[delta_x as u8, delta_y as u8])
            }
            LifecycleSection2Coordinates::Absolute { x, y, scalar }
                if context.protocol_revision >= 0x01d0
                    && scalar.is_some() == (context.protocol_revision >= 0x0200) =>
            {
                out.extend_from_slice(&x.to_le_bytes());
                out.extend_from_slice(&y.to_le_bytes());
                if let Some(value) = scalar {
                    out.extend_from_slice(&value.to_le_bytes());
                }
            }
            _ => {
                return Err(crate::codec::WireError::InvalidValue {
                    offset: out.len(),
                    field: "section-2 revision representation",
                });
            }
        }
    });
    section!(&packet.section_3, false, record, {
        push_reference(
            &mut out,
            record.value.secondary,
            context.secondary_reference_width,
        )?;
    });
    section!(&packet.section_4, false, record, {
        out.extend_from_slice(&record.value.to_le_bytes());
    });
    section!(&packet.section_5, false, record, {
        push_reference(
            &mut out,
            record.value.secondary,
            context.secondary_reference_width,
        )?;
    });
    section!(&packet.section_6, false, record, {
        out.extend_from_slice(&encode_lifecycle_packed_rectangle(record.value));
    });
    section!(&packet.section_7, false, record, {
        out.extend_from_slice(&encode_lifecycle_packed_rectangle(record.value));
    });
    section!(&packet.section_8, false, record, {
        out.extend_from_slice(&encode_lifecycle_interpolated_position(
            record.value,
            context.protocol_revision,
        )?);
    });
    if context.protocol_revision >= 0x0200 {
        section!(&packet.section_9, true, record, {
            out.extend_from_slice(&encode_lifecycle_typed_value_list(&record.value).map_err(
                |_| crate::codec::WireError::InvalidValue {
                    offset: out.len(),
                    field: "section-9 typed values",
                },
            )?);
        });
    } else if !packet.section_9.is_empty() {
        return Err(crate::codec::WireError::InvalidValue {
            offset: out.len(),
            field: "section-9 revision gate",
        });
    }
    if context.protocol_revision >= 0x0202 {
        push_count(
            &mut out,
            usize::from(packet.section_10.is_some()),
            "section-10 terminal count",
        )?;
        if let Some(record) = &packet.section_10 {
            push_record_prefix(&mut out, record, context, true)?;
            decode_lifecycle_particle_properties(
                &record.value.property_tail,
                context.maximum_particle_depth,
                context.maximum_particle_value_count,
            )?;
            out.extend_from_slice(&encode_lifecycle_visual_state_block(
                &record.value,
                LifecycleVisualScalarEncoding::Float32,
            )?);
        }
    } else if packet.section_10.is_some() {
        return Err(crate::codec::WireError::InvalidValue {
            offset: out.len(),
            field: "section-10 revision gate",
        });
    }
    if let Some(state) = packet.trailing_state {
        if packet.section_10.is_some() {
            return Err(crate::codec::WireError::InvalidValue {
                offset: out.len(),
                field: "trailing state after section 10",
            });
        }
        out.push(state);
    }
    Ok(out)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MapSection9Entry5161687 {
    pub tag: u8,
    pub value: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MapSection9Value5161687 {
    pub entries: Vec<MapSection9Entry5161687>,
}

fn decode_map_section_9_entries_reader(
    reader: &mut crate::codec::WireReader<'_>,
    maximum_entries: usize,
) -> Result<Vec<MapSection9Entry5161687>, crate::codec::WireError> {
    let count = usize::from(reader.read_u16_be()?);
    if count > maximum_entries {
        return Err(crate::codec::WireError::InvalidValue {
            offset: reader.position() - 2,
            field: "map section-9 entry count",
        });
    }
    let mut entries = Vec::with_capacity(count);
    for _ in 0..count {
        entries.push(MapSection9Entry5161687 {
            tag: reader.read_u8()?,
            value: reader.read_u32_le()?,
        });
    }
    Ok(entries)
}

pub fn decode_map_section_9_entries_516_1687(
    payload: &[u8],
    maximum_entries: usize,
) -> Result<Vec<MapSection9Entry5161687>, crate::codec::WireError> {
    let mut reader = crate::codec::WireReader::new(payload);
    let entries = decode_map_section_9_entries_reader(&mut reader, maximum_entries)?;
    reader.finish()?;
    Ok(entries)
}

pub fn encode_map_section_9_entries_516_1687(
    entries: &[MapSection9Entry5161687],
) -> Result<Vec<u8>, crate::codec::WireError> {
    let count =
        u16::try_from(entries.len()).map_err(|_| crate::codec::WireError::InvalidValue {
            offset: 0,
            field: "map section-9 entry count",
        })?;
    let mut writer = crate::codec::WireWriter::new();
    writer.write_u16_be(count);
    for entry in entries {
        writer.write_u8(entry.tag);
        writer.write_u32_le(entry.value);
    }
    Ok(writer.into_inner())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MapPostSections5161687 {
    pub trailing_state: Option<u8>,
    pub ignored_padding: Vec<u8>,
}

pub fn decode_map_post_sections_516_1687(payload: &[u8]) -> MapPostSections5161687 {
    MapPostSections5161687 {
        trailing_state: payload.first().copied(),
        ignored_padding: payload.get(1..).unwrap_or_default().to_vec(),
    }
}

pub fn encode_map_post_sections_516_1687(
    value: &MapPostSections5161687,
) -> Result<Vec<u8>, crate::codec::WireError> {
    if value.trailing_state.is_none() && !value.ignored_padding.is_empty() {
        return Err(crate::codec::WireError::InvalidValue {
            offset: 0,
            field: "map post-section padding requires trailing state",
        });
    }
    let mut output = Vec::with_capacity(
        usize::from(value.trailing_state.is_some()) + value.ignored_padding.len(),
    );
    if let Some(state) = value.trailing_state {
        output.push(state);
    }
    output.extend_from_slice(&value.ignored_padding);
    Ok(output)
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MapSection9State5161687 {
    values: Vec<(u32, Option<u16>, Vec<MapSection9Entry5161687>)>,
}

impl MapSection9State5161687 {
    #[must_use]
    pub fn entries(
        &self,
        primary: u32,
        context: Option<u16>,
    ) -> Option<&[MapSection9Entry5161687]> {
        self.values.iter().find_map(|(p, candidate, entries)| {
            (*p == primary && *candidate == context).then_some(entries.as_slice())
        })
    }

    /// Apply only records from a completely validated world-update packet.
    pub fn commit_validated(&mut self, records: &[LifecycleMixedRecord<MapSection9Value5161687>]) {
        for record in records {
            if let Some(existing) = self.values.iter_mut().find(|(primary, context, _)| {
                *primary == record.primary && *context == record.context
            }) {
                existing.2.clone_from(&record.value.entries);
            } else {
                self.values
                    .push((record.primary, record.context, record.value.entries.clone()));
            }
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MapPostSectionsState5161687 {
    trailing_state: Option<u8>,
}

impl MapPostSectionsState5161687 {
    #[must_use]
    pub const fn trailing_state(&self) -> Option<u8> {
        self.trailing_state
    }
    pub fn commit_validated(&mut self, value: &MapPostSections5161687) {
        if let Some(state) = value.trailing_state {
            self.trailing_state = Some(state);
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MapSection10VisualReset5161687 {
    pub fixed_zero_body: [u8; 9],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MapWorldUpdateSections5161687 {
    pub section_1: Vec<LifecycleMixedRecord<()>>,
    pub section_2: Vec<LifecycleMixedRecord<LifecycleSection2Coordinates>>,
    pub section_3: Vec<LifecycleMixedRecord<LifecycleReferencePair>>,
    pub section_4: Vec<LifecycleMixedRecord<u8>>,
    pub section_5: Vec<LifecycleMixedRecord<LifecycleReferencePair>>,
    pub section_6: Vec<LifecycleMixedRecord<LifecyclePackedRectangle>>,
    pub section_7: Vec<LifecycleMixedRecord<LifecyclePackedRectangle>>,
    pub section_8: Vec<LifecycleMixedRecord<LifecycleInterpolatedPosition>>,
    pub section_9: Vec<LifecycleMixedRecord<MapSection9Value5161687>>,
    pub section_10: Vec<LifecycleMixedRecord<MapSection10VisualReset5161687>>,
    pub trailing_state: Option<u8>,
    pub ignored_padding: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MapWorldUpdate5161687 {
    pub prefix: MapUpdatePrefix5161687,
    pub sections: MapWorldUpdateSections5161687,
}

/// Canonical walker for the retained current-revision 95/105-byte world
/// updates. Unlike `0x0008`, section 4's receiver field is one byte.
pub fn decode_map_world_update_516_1687(
    payload: &[u8],
    value_context: MapInternalValueCodecContext,
) -> Result<MapWorldUpdate5161687, crate::codec::WireError> {
    let (prefix, remainder) = decode_map_update_prefix_516_1687(payload, value_context)?;
    let mut r = crate::codec::WireReader::new(remainder);
    macro_rules! records {
        ($body:expr) => {{
            let count = read_count(&mut r)?;
            let mut records = Vec::with_capacity(count);
            for _ in 0..count {
                let (primary, context) = read_mixed_record_prefix(
                    &mut r,
                    LifecycleMixedCodecContext::PINNED_516_1687,
                    false,
                )?;
                records.push(LifecycleMixedRecord {
                    primary,
                    context,
                    value: $body,
                });
            }
            records
        }};
    }
    let section_1 = records!(());
    let section_2 = records!(LifecycleSection2Coordinates::Absolute {
        x: r.read_u16_le()?,
        y: r.read_u16_le()?,
        scalar: Some(r.read_u16_le()?),
    });
    let section_3 = records!(LifecycleReferencePair {
        secondary: r.read_u32_le()?
    });
    let section_4 = records!(r.read_u8()?);
    let section_5 = records!(LifecycleReferencePair {
        secondary: r.read_u32_le()?
    });
    let section_6 = records!(LifecyclePackedRectangle {
        x: r.read_i16_le()?,
        y: r.read_i16_le()?,
        width: r.read_u16_le()?,
        height: r.read_u16_le()?
    });
    let section_7 = records!(LifecyclePackedRectangle {
        x: r.read_i16_le()?,
        y: r.read_i16_le()?,
        width: r.read_u16_le()?,
        height: r.read_u16_le()?
    });
    let section_8 = records!(LifecycleInterpolatedPosition {
        x: r.read_u16_le()?,
        y: r.read_u16_le()?,
        scalar: LifecycleInterpolationScalar::ExplicitBits(r.read_u32_le()?)
    });
    let section_9 = records!(MapSection9Value5161687 {
        entries: decode_map_section_9_entries_reader(&mut r, u16::MAX as usize)?
    });
    let count_10 = read_count(&mut r)?;
    let mut section_10 = Vec::with_capacity(count_10);
    for _ in 0..count_10 {
        let (primary, context) =
            read_mixed_record_prefix(&mut r, LifecycleMixedCodecContext::PINNED_516_1687, true)?;
        let discriminator = r.read_u32_le()?;
        if discriminator != 0 || r.remaining_len() < 9 {
            return Err(crate::codec::WireError::InvalidValue {
                offset: r.position() - 4,
                field: "retained map section-10 visual reset",
            });
        }
        let fixed_zero_body = r.read_array::<9>()?;
        if fixed_zero_body != [0; 9] {
            return Err(crate::codec::WireError::InvalidValue {
                offset: r.position() - 9,
                field: "retained map section-10 zero body",
            });
        }
        section_10.push(LifecycleMixedRecord {
            primary,
            context,
            value: MapSection10VisualReset5161687 { fixed_zero_body },
        });
    }
    let post_sections = decode_map_post_sections_516_1687(r.remaining());
    Ok(MapWorldUpdate5161687 {
        prefix,
        sections: MapWorldUpdateSections5161687 {
            section_1,
            section_2,
            section_3,
            section_4,
            section_5,
            section_6,
            section_7,
            section_8,
            section_9,
            section_10,
            trailing_state: post_sections.trailing_state,
            ignored_padding: post_sections.ignored_padding,
        },
    })
}

/// Symmetric encoder for the pinned current-revision counted world update.
pub fn encode_map_world_update_516_1687(
    value: &MapWorldUpdate5161687,
    value_context: MapInternalValueCodecContext,
) -> Result<Vec<u8>, crate::codec::WireError> {
    let mut out = encode_map_update_prefix_516_1687(&value.prefix, value_context)?;
    fn count(
        out: &mut Vec<u8>,
        n: usize,
        field: &'static str,
    ) -> Result<(), crate::codec::WireError> {
        out.push(
            u8::try_from(n).map_err(|_| crate::codec::WireError::InvalidValue {
                offset: out.len(),
                field,
            })?,
        );
        Ok(())
    }
    fn prefix<T>(out: &mut Vec<u8>, record: &LifecycleMixedRecord<T>) {
        out.extend_from_slice(&record.primary.to_le_bytes());
        out.extend_from_slice(
            &record
                .context
                .expect("map records always have context")
                .to_le_bytes(),
        );
    }
    macro_rules! section {
        ($records:expr, $record:ident, $body:block) => {{
            count(&mut out, $records.len(), "map section count")?;
            for $record in $records {
                if $record.context.is_none() {
                    return Err(crate::codec::WireError::InvalidValue {
                        offset: out.len(),
                        field: "map record context",
                    });
                }
                prefix(&mut out, $record);
                $body
            }
        }};
    }
    let s = &value.sections;
    section!(&s.section_1, record, {});
    section!(&s.section_2, record, {
        let LifecycleSection2Coordinates::Absolute {
            x,
            y,
            scalar: Some(scalar),
        } = record.value
        else {
            return Err(crate::codec::WireError::InvalidValue {
                offset: out.len(),
                field: "map section-2 coordinates",
            });
        };
        out.extend_from_slice(&x.to_le_bytes());
        out.extend_from_slice(&y.to_le_bytes());
        out.extend_from_slice(&scalar.to_le_bytes());
    });
    section!(&s.section_3, record, {
        out.extend_from_slice(&record.value.secondary.to_le_bytes());
    });
    section!(&s.section_4, record, {
        out.push(record.value);
    });
    section!(&s.section_5, record, {
        out.extend_from_slice(&record.value.secondary.to_le_bytes());
    });
    section!(&s.section_6, record, {
        out.extend_from_slice(&record.value.x.to_le_bytes());
        out.extend_from_slice(&record.value.y.to_le_bytes());
        out.extend_from_slice(&record.value.width.to_le_bytes());
        out.extend_from_slice(&record.value.height.to_le_bytes());
    });
    section!(&s.section_7, record, {
        out.extend_from_slice(&record.value.x.to_le_bytes());
        out.extend_from_slice(&record.value.y.to_le_bytes());
        out.extend_from_slice(&record.value.width.to_le_bytes());
        out.extend_from_slice(&record.value.height.to_le_bytes());
    });
    section!(&s.section_8, record, {
        out.extend_from_slice(&record.value.x.to_le_bytes());
        out.extend_from_slice(&record.value.y.to_le_bytes());
        let LifecycleInterpolationScalar::ExplicitBits(bits) = record.value.scalar else {
            return Err(crate::codec::WireError::InvalidValue {
                offset: out.len(),
                field: "map section-8 scalar",
            });
        };
        out.extend_from_slice(&bits.to_le_bytes());
    });
    section!(&s.section_9, record, {
        out.extend_from_slice(&encode_map_section_9_entries_516_1687(
            &record.value.entries,
        )?);
    });
    section!(&s.section_10, record, {
        if record.value.fixed_zero_body != [0; 9] {
            return Err(crate::codec::WireError::InvalidValue {
                offset: out.len(),
                field: "map section-10 zero body",
            });
        }
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&record.value.fixed_zero_body);
    });
    out.extend_from_slice(&encode_map_post_sections_516_1687(
        &MapPostSections5161687 {
            trailing_state: s.trailing_state,
            ignored_padding: s.ignored_padding.clone(),
        },
    )?);
    Ok(out)
}

/// Conservative classification for an unrecognized lifecycle payload.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpaqueAtomLifecycleEvidence {
    Empty,
    UnrecognizedPrefix(u8),
}

impl AtomLifecyclePayload<'_> {
    pub const fn form(self) -> AtomLifecycleForm {
        match self {
            Self::Creation(_) => AtomLifecycleForm::Creation,
            Self::Removal(_) => AtomLifecycleForm::Removal,
            Self::AppearanceChange { .. } => AtomLifecycleForm::AppearanceChange,
            Self::SpatialChange { .. } => AtomLifecycleForm::SpatialChange,
            Self::DirectionChange { .. } => AtomLifecycleForm::DirectionChange,
            Self::CombinedChange { .. } => AtomLifecycleForm::CombinedChange,
            Self::Unknown(_) => AtomLifecycleForm::Unknown,
        }
    }

    pub const fn opaque_evidence(self) -> Option<OpaqueAtomLifecycleEvidence> {
        match self {
            Self::Unknown([]) => Some(OpaqueAtomLifecycleEvidence::Empty),
            Self::Unknown([first, ..]) => {
                Some(OpaqueAtomLifecycleEvidence::UnrecognizedPrefix(*first))
            }
            _ => None,
        }
    }

    pub fn section_counts(self) -> Option<[u8; 10]> {
        let mut counts = [0; 10];
        match self {
            Self::Creation(batch) => counts[1] = batch.record_count,
            Self::Removal(batch) => counts[0] = u8::try_from(batch.record_count()).ok()?,
            Self::AppearanceChange { .. } => counts[4] = 1,
            Self::SpatialChange { .. } => counts[1] = 1,
            Self::DirectionChange { .. } => counts[3] = 1,
            Self::CombinedChange { .. } => {
                counts[1] = 1;
                counts[3] = 1;
            }
            Self::Unknown(_) => return None,
        }
        Some(counts)
    }
}

pub fn decode_atom_lifecycle_payload_bounded(
    payload: &[u8],
    maximum: usize,
) -> Result<AtomLifecyclePayload<'_>, DecodeError> {
    if payload.len() > maximum {
        return Err(DecodeError::FrameTooLarge {
            declared: payload.len(),
            maximum,
        });
    }
    if payload.starts_with(&[1, 0]) && (payload.len() == 12 || payload.len() >= 65) {
        return decode_atom_creation_batch(payload).map(AtomLifecyclePayload::Creation);
    }
    if payload.starts_with(&[1, 1]) {
        return decode_atom_removal_batch(payload).map(AtomLifecyclePayload::Removal);
    }
    let decoded = match payload.len() {
        22 => AtomLifecyclePayload::AppearanceChange {
            fields: decode_appearance_reassignment_fields(payload)?,
            raw: payload,
        },
        34 => AtomLifecyclePayload::SpatialChange {
            fields: decode_object_spatial_update_fields(payload)?,
            raw: payload,
        },
        29 => AtomLifecyclePayload::DirectionChange {
            fields: decode_direction_update_fields(payload)?,
            raw: payload,
        },
        51 => AtomLifecyclePayload::CombinedChange {
            fields: decode_combined_object_update_fields(payload)?,
            raw: payload,
        },
        _ => {
            // Prefix 01 00 is shared by creation and several fixed update
            // forms. Once none of their proven lengths matched, retaining it
            // as Unknown would let an encoder bypass a malformed known-family
            // candidate. Other prefixes remain forward-compatible.
            if payload.starts_with(&[1, 0]) {
                return Err(DecodeError::InvalidInitializationPacket);
            }
            AtomLifecyclePayload::Unknown(payload)
        }
    };
    Ok(decoded)
}

pub fn encode_atom_lifecycle_payload(
    value: AtomLifecyclePayload<'_>,
) -> Result<Vec<u8>, DecodeError> {
    match value {
        AtomLifecyclePayload::Creation(batch) => encode_atom_creation_batch_payload(batch),
        AtomLifecyclePayload::Removal(batch) => encode_atom_removal_batch_payload(batch),
        AtomLifecyclePayload::AppearanceChange { fields, raw } => {
            (decode_appearance_reassignment_fields(raw)? == fields)
                .then(|| raw.to_vec())
                .ok_or(DecodeError::InvalidInitializationPacket)
        }
        AtomLifecyclePayload::SpatialChange { fields, raw } => {
            (decode_object_spatial_update_fields(raw)? == fields)
                .then(|| raw.to_vec())
                .ok_or(DecodeError::InvalidInitializationPacket)
        }
        AtomLifecyclePayload::DirectionChange { fields, raw } => {
            (decode_direction_update_fields(raw)? == fields)
                .then(|| raw.to_vec())
                .ok_or(DecodeError::InvalidInitializationPacket)
        }
        AtomLifecyclePayload::CombinedChange { fields, raw } => {
            (decode_combined_object_update_fields(raw)? == fields)
                .then(|| raw.to_vec())
                .ok_or(DecodeError::InvalidInitializationPacket)
        }
        AtomLifecyclePayload::Unknown(raw) => {
            if !matches!(
                decode_atom_lifecycle_payload_bounded(raw, raw.len())?,
                AtomLifecyclePayload::Unknown(_)
            ) {
                return Err(DecodeError::InvalidInitializationPacket);
            }
            Ok(raw.to_vec())
        }
    }
}

pub fn decode_viewport_delta_code(payload: &[u8]) -> Result<u32, DecodeError> {
    if payload.len() != 15 || payload[..3] != [8, 1, 1] || payload[7..].iter().any(|&b| b != 0) {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    Ok(u32::from_le_bytes(
        payload[3..7].try_into().expect("length checked"),
    ))
}

pub fn decode_viewport_initial_index(payload: &[u8]) -> Result<u32, DecodeError> {
    if payload.len() != 26 || payload[..3] != [9, 1, 3] || payload[18..].iter().any(|&b| b != 0) {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    Ok(u32::from_le_bytes(
        payload[14..18].try_into().expect("length checked"),
    ))
}

pub fn encode_viewport_delta_code_payload(code: u32) -> [u8; 15] {
    let mut out = [0; 15];
    out[..3].copy_from_slice(&[8, 1, 1]);
    out[3..7].copy_from_slice(&code.to_le_bytes());
    out
}

/// Encode the only observed initial-index envelope. Its retained fixed words
/// are capture invariants for 516.1687.
pub fn encode_viewport_initial_index_payload(index: u32) -> [u8; 26] {
    let mut out = [0; 26];
    out[..14].copy_from_slice(&[9, 1, 3, 0, 0, 0, 0, 1, 0, 5, 0, 0, 0, 1]);
    out[14..18].copy_from_slice(&index.to_le_bytes());
    out
}

pub fn decode_view_bounds(payload: &[u8]) -> Result<[u16; 12], DecodeError> {
    if payload.len() != 24 {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    let mut values = [0_u16; 12];
    for (index, value) in values.iter_mut().enumerate() {
        let offset = index * 2;
        *value = u16::from_le_bytes([payload[offset], payload[offset + 1]]);
    }
    Ok(values)
}

pub fn encode_view_bounds_payload(values: [u16; 12]) -> Vec<u8> {
    let mut payload = Vec::with_capacity(24);
    for value in values {
        payload.extend_from_slice(&value.to_le_bytes());
    }
    payload
}

pub fn decode_view_dimensions(payload: &[u8]) -> Result<(u16, u16), DecodeError> {
    let values = decode_view_bounds(payload)?;
    Ok((values[6], values[7]))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ViewOverscan {
    /// Extra cells before the core view on the horizontal and vertical axes.
    pub leading: [u16; 2],
    /// Extra cells after the core view on the horizontal and vertical axes.
    pub trailing: [u16; 2],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ViewLayout {
    pub world_width: u16,
    pub world_height: u16,
    pub outer_span: [u16; 2],
    pub padded_span: [u16; 2],
    pub view_size: [u16; 2],
    pub overscan: ViewOverscan,
}

pub fn decode_view_layout(payload: &[u8]) -> Result<ViewLayout, DecodeError> {
    let words = decode_view_bounds(payload)?;
    Ok(ViewLayout {
        world_width: words[0],
        world_height: words[1],
        outer_span: [words[2], words[3]],
        padded_span: [words[4], words[5]],
        view_size: [words[6], words[7]],
        overscan: ViewOverscan {
            leading: [words[8], words[9]],
            trailing: [words[10], words[11]],
        },
    })
}

pub fn encode_view_layout_payload(value: ViewLayout) -> Vec<u8> {
    encode_view_bounds_payload([
        value.world_width,
        value.world_height,
        value.outer_span[0],
        value.outer_span[1],
        value.padded_span[0],
        value.padded_span[1],
        value.view_size[0],
        value.view_size[1],
        value.overscan.leading[0],
        value.overscan.leading[1],
        value.overscan.trailing[0],
        value.overscan.trailing[1],
    ])
}

/// A resource-name registration emitted by 516.1687 for `browse_rsc()`.
///
/// Controlled cache-hit and cache-miss captures have the same packet. The
/// leading word is therefore not a cache status; its exact meaning remains
/// unknown and is retained without interpretation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResourceName<'a> {
    /// Zero-based registration index. A controlled two-resource world emitted
    /// prefixes 0 then 1 in `browse_rsc()` order.
    pub registration_index: u32,
    pub filename: &'a str,
}

pub fn decode_resource_name(payload: &[u8]) -> Result<ResourceName<'_>, DecodeError> {
    if payload.len() < 5 || payload.last() != Some(&0) {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    let filename = std::str::from_utf8(&payload[4..payload.len() - 1])
        .map_err(|_| DecodeError::InvalidInitializationPacket)?;
    if filename.as_bytes().contains(&0) {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    Ok(ResourceName {
        registration_index: u32::from_le_bytes(payload[..4].try_into().expect("length checked")),
        filename,
    })
}

pub fn encode_resource_name_payload(
    registration_index: u32,
    filename: &str,
) -> Result<Vec<u8>, DecodeError> {
    if filename.as_bytes().contains(&0) {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    let mut payload = Vec::with_capacity(5 + filename.len());
    payload.extend_from_slice(&registration_index.to_le_bytes());
    payload.extend_from_slice(filename.as_bytes());
    payload.push(0);
    Ok(payload)
}

/// The 516.1687 `browse()` wire body: NUL-terminated HTML, NUL-terminated
/// window/options string, and one still-unidentified control byte.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BrowserContent<'a> {
    /// HTML bytes exactly as supplied by the world. BYOND does not put an
    /// encoding marker on this field, so accepting only UTF-8 loses valid
    /// legacy world content.
    pub html: &'a [u8],
    /// Semicolon-separated browse options, retained as wire bytes for the
    /// same reason as `html`.
    pub options: &'a [u8],
    /// Capture-backed operation byte: zero installs/updates content and one,
    /// with empty HTML, closes the selected browser window.
    pub operation: u8,
}

pub const DEFAULT_MAX_BROWSER_HTML_LEN: usize = 4 * 1024 * 1024;
pub const DEFAULT_MAX_BROWSER_OPTIONS_LEN: usize = 64 * 1024;

pub fn decode_browser_content(payload: &[u8]) -> Result<BrowserContent<'_>, DecodeError> {
    decode_browser_content_with_limits(
        payload,
        DEFAULT_MAX_BROWSER_HTML_LEN,
        DEFAULT_MAX_BROWSER_OPTIONS_LEN,
    )
}

pub fn decode_browser_content_with_limits(
    payload: &[u8],
    maximum_html_len: usize,
    maximum_options_len: usize,
) -> Result<BrowserContent<'_>, DecodeError> {
    let html_end = payload
        .iter()
        .position(|&byte| byte == 0)
        .ok_or(DecodeError::InvalidInitializationPacket)?;
    let options_start = html_end + 1;
    let options_end = payload[options_start..]
        .iter()
        .position(|&byte| byte == 0)
        .map(|offset| options_start + offset)
        .ok_or(DecodeError::InvalidInitializationPacket)?;
    if html_end > maximum_html_len {
        return Err(DecodeError::FrameTooLarge {
            declared: html_end,
            maximum: maximum_html_len,
        });
    }
    let options_len = options_end - options_start;
    if options_len > maximum_options_len {
        return Err(DecodeError::FrameTooLarge {
            declared: options_len,
            maximum: maximum_options_len,
        });
    }
    if options_end + 2 != payload.len() {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    Ok(BrowserContent {
        html: &payload[..html_end],
        options: &payload[options_start..options_end],
        operation: payload[options_end + 1],
    })
}

pub fn encode_browser_content_payload(
    html: &[u8],
    options: &[u8],
    operation: u8,
) -> Result<Vec<u8>, DecodeError> {
    if html.contains(&0) || options.contains(&0) {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    let mut payload = Vec::with_capacity(html.len() + options.len() + 3);
    payload.extend_from_slice(html);
    payload.push(0);
    payload.extend_from_slice(options);
    payload.push(0);
    payload.push(operation);
    Ok(payload)
}

pub fn encode_browser_content_payload_with_limits(
    html: &[u8],
    options: &[u8],
    operation: u8,
    maximum_html_len: usize,
    maximum_options_len: usize,
) -> Result<Vec<u8>, DecodeError> {
    if html.len() > maximum_html_len || options.len() > maximum_options_len {
        return Err(DecodeError::FrameTooLarge {
            declared: html.len().max(options.len()),
            maximum: if html.len() > maximum_html_len {
                maximum_html_len
            } else {
                maximum_options_len
            },
        });
    }
    encode_browser_content_payload(html, options, operation)
}

impl BrowserContent<'_> {
    /// Controlled create/update/close probes use zero for content and one for
    /// an empty-HTML close operation.
    pub fn is_close(&self) -> bool {
        self.html.is_empty() && self.operation == 1
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TargetedOutput<'a> {
    pub text: &'a [u8],
    pub control: &'a [u8],
}

pub const DEFAULT_MAX_TARGETED_OUTPUT_VALUE_LEN: usize = 4 * 1024 * 1024;
pub const DEFAULT_MAX_TARGETED_OUTPUT_CONTROL_LEN: usize = 64 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WinsetCommand<'a> {
    pub control: &'a [u8],
    pub parameters: &'a [u8],
}

pub const DEFAULT_MAX_WINSET_CONTROL_LEN: usize = 64 * 1024;
pub const DEFAULT_MAX_WINSET_PARAMETERS_LEN: usize = 1024 * 1024;

fn decode_two_nul_strings(payload: &[u8]) -> Result<(&[u8], &[u8]), DecodeError> {
    let first_end = payload
        .iter()
        .position(|byte| *byte == 0)
        .ok_or(DecodeError::InvalidInitializationPacket)?;
    let second_start = first_end + 1;
    let second_end = payload[second_start..]
        .iter()
        .position(|byte| *byte == 0)
        .map(|offset| second_start + offset)
        .ok_or(DecodeError::InvalidInitializationPacket)?;
    if second_end + 1 != payload.len() {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    Ok((&payload[..first_end], &payload[second_start..second_end]))
}

pub fn decode_targeted_output(payload: &[u8]) -> Result<TargetedOutput<'_>, DecodeError> {
    decode_targeted_output_with_limits(
        payload,
        DEFAULT_MAX_TARGETED_OUTPUT_VALUE_LEN,
        DEFAULT_MAX_TARGETED_OUTPUT_CONTROL_LEN,
    )
}

pub fn decode_targeted_output_with_limits(
    payload: &[u8],
    maximum_value_len: usize,
    maximum_control_len: usize,
) -> Result<TargetedOutput<'_>, DecodeError> {
    let (text, control) = decode_two_nul_strings(payload)?;
    if text.len() > maximum_value_len {
        return Err(DecodeError::FrameTooLarge {
            declared: text.len(),
            maximum: maximum_value_len,
        });
    }
    if control.len() > maximum_control_len {
        return Err(DecodeError::FrameTooLarge {
            declared: control.len(),
            maximum: maximum_control_len,
        });
    }
    Ok(TargetedOutput { text, control })
}

pub fn decode_winset_command(payload: &[u8]) -> Result<WinsetCommand<'_>, DecodeError> {
    decode_winset_command_with_limits(
        payload,
        DEFAULT_MAX_WINSET_CONTROL_LEN,
        DEFAULT_MAX_WINSET_PARAMETERS_LEN,
    )
}

pub fn decode_winset_command_with_limits(
    payload: &[u8],
    maximum_control_len: usize,
    maximum_parameters_len: usize,
) -> Result<WinsetCommand<'_>, DecodeError> {
    let (control, parameters) = decode_two_nul_strings(payload)?;
    if control.len() > maximum_control_len {
        return Err(DecodeError::FrameTooLarge {
            declared: control.len(),
            maximum: maximum_control_len,
        });
    }
    if parameters.len() > maximum_parameters_len {
        return Err(DecodeError::FrameTooLarge {
            declared: parameters.len(),
            maximum: maximum_parameters_len,
        });
    }
    Ok(WinsetCommand {
        control,
        parameters,
    })
}

fn encode_two_nul_strings(first: &[u8], second: &[u8]) -> Result<Vec<u8>, DecodeError> {
    if first.contains(&0) || second.contains(&0) {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    let mut payload = Vec::with_capacity(first.len() + second.len() + 2);
    payload.extend_from_slice(first);
    payload.push(0);
    payload.extend_from_slice(second);
    payload.push(0);
    Ok(payload)
}

pub fn encode_targeted_output_payload(text: &[u8], control: &[u8]) -> Result<Vec<u8>, DecodeError> {
    encode_two_nul_strings(text, control)
}

pub fn encode_targeted_output_payload_with_limits(
    value: &[u8],
    control: &[u8],
    maximum_value_len: usize,
    maximum_control_len: usize,
) -> Result<Vec<u8>, DecodeError> {
    if value.len() > maximum_value_len || control.len() > maximum_control_len {
        return Err(DecodeError::FrameTooLarge {
            declared: value.len().max(control.len()),
            maximum: if value.len() > maximum_value_len {
                maximum_value_len
            } else {
                maximum_control_len
            },
        });
    }
    encode_targeted_output_payload(value, control)
}

pub fn encode_winset_command_payload(
    control: &[u8],
    parameters: &[u8],
) -> Result<Vec<u8>, DecodeError> {
    encode_two_nul_strings(control, parameters)
}

pub fn encode_winset_command_payload_with_limits(
    control: &[u8],
    parameters: &[u8],
    maximum_control_len: usize,
    maximum_parameters_len: usize,
) -> Result<Vec<u8>, DecodeError> {
    if control.len() > maximum_control_len || parameters.len() > maximum_parameters_len {
        return Err(DecodeError::FrameTooLarge {
            declared: control.len().max(parameters.len()),
            maximum: if control.len() > maximum_control_len {
                maximum_control_len
            } else {
                maximum_parameters_len
            },
        });
    }
    encode_winset_command_payload(control, parameters)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SoundCommand {
    pub resource_index: u16,
    pub flags: u32,
    pub channel: u8,
    pub volume_wire: u8,
    pub trailing: u8,
    pub extension: Option<SoundExtension>,
    pub spatial_extension: Option<SoundSpatialExtension>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SoundExtension {
    pub marker: u8,
    pub pan_wire: u8,
    pub reserved: u8,
    pub frequency_bits: u32,
    pub priority: u8,
    pub status: u8,
    pub environment: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SoundSpatialExtension {
    pub marker: u8,
    pub x_bits: u32,
    pub y_bits: u32,
    pub z_bits: u32,
    pub falloff_bits: u32,
}

impl SoundCommand {
    pub fn is_stop(self) -> bool {
        self.resource_index == u16::MAX
    }
}

pub fn decode_sound_command(payload: &[u8]) -> Result<SoundCommand, DecodeError> {
    if payload.len() != 9 && payload.len() != 19 && payload.len() != 26 {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    Ok(SoundCommand {
        resource_index: u16::from_le_bytes([payload[0], payload[1]]),
        flags: u32::from_le_bytes(payload[2..6].try_into().expect("length checked")),
        channel: payload[6],
        volume_wire: payload[7],
        trailing: payload[8],
        extension: (payload.len() == 19).then(|| SoundExtension {
            marker: payload[9],
            pan_wire: payload[10],
            reserved: payload[11],
            frequency_bits: u32::from_le_bytes(payload[12..16].try_into().expect("length checked")),
            priority: payload[16],
            status: payload[17],
            environment: payload[18],
        }),
        spatial_extension: (payload.len() == 26).then(|| SoundSpatialExtension {
            marker: payload[9],
            x_bits: u32::from_le_bytes(payload[10..14].try_into().expect("length checked")),
            y_bits: u32::from_le_bytes(payload[14..18].try_into().expect("length checked")),
            z_bits: u32::from_le_bytes(payload[18..22].try_into().expect("length checked")),
            falloff_bits: u32::from_le_bytes(payload[22..26].try_into().expect("length checked")),
        }),
    })
}

pub fn encode_sound_command_payload(value: SoundCommand) -> Vec<u8> {
    let len = if value.spatial_extension.is_some() {
        26
    } else if value.extension.is_some() {
        19
    } else {
        9
    };
    let mut payload = vec![0; len];
    payload[..2].copy_from_slice(&value.resource_index.to_le_bytes());
    payload[2..6].copy_from_slice(&value.flags.to_le_bytes());
    payload[6] = value.channel;
    payload[7] = value.volume_wire;
    payload[8] = value.trailing;
    if let Some(extension) = value.extension {
        payload[9] = extension.marker;
        payload[10] = extension.pan_wire;
        payload[11] = extension.reserved;
        payload[12..16].copy_from_slice(&extension.frequency_bits.to_le_bytes());
        payload[16] = extension.priority;
        payload[17] = extension.status;
        payload[18] = extension.environment;
    }
    if let Some(extension) = value.spatial_extension {
        payload[9] = extension.marker;
        payload[10..14].copy_from_slice(&extension.x_bits.to_le_bytes());
        payload[14..18].copy_from_slice(&extension.y_bits.to_le_bytes());
        payload[18..22].copy_from_slice(&extension.z_bits.to_le_bytes());
        payload[22..26].copy_from_slice(&extension.falloff_bits.to_le_bytes());
    }
    payload
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatPanelUpdate<'a> {
    pub fixed_prefix: [u8; 13],
    pub panels: Vec<&'a [u8]>,
    pub control: [u8; 11],
    pub row_count: u16,
    pub rows: &'a [u8],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatValue<'a> {
    Null,
    Text(&'a [u8]),
    NumberBits(u32),
    ReferenceType1(&'a [u8]),
    ReferenceType3(&'a [u8]),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StatRow<'a> {
    pub label: &'a [u8],
    pub value: StatValue<'a>,
    pub row_id: u16,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatPanelDelta<'a> {
    pub generation: u8,
    pub additions: Vec<StatRow<'a>>,
    pub deletions: Vec<u16>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatPanelRefresh<'a> {
    pub generation: u8,
    pub panels: Vec<&'a [u8]>,
    pub selected_panel: u16,
    pub additions: Vec<StatRow<'a>>,
    pub deletions: Vec<u16>,
}

pub fn decode_stat_panel_refresh(payload: &[u8]) -> Result<StatPanelRefresh<'_>, DecodeError> {
    if payload.len() < 10 || payload[0] != 0x06 {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    let generation = payload[1];
    let panel_count = usize::from(u16::from_le_bytes([payload[2], payload[3]]));
    let mut rest = &payload[4..];
    if panel_count > rest.len() {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    let mut panels = Vec::with_capacity(panel_count);
    for _ in 0..panel_count {
        let end = rest
            .iter()
            .position(|byte| *byte == 0)
            .ok_or(DecodeError::InvalidInitializationPacket)?;
        panels.push(&rest[..end]);
        rest = &rest[end + 1..];
    }
    if rest.len() < 6 {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    let selected_panel = u16::from_le_bytes([rest[0], rest[1]]);
    let addition_count = u16::from_le_bytes([rest[2], rest[3]]);
    let (additions, rest) = decode_stat_row_prefix(&rest[4..], addition_count)?;
    if rest.len() < 2 {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    let deletion_count = usize::from(u16::from_le_bytes([rest[0], rest[1]]));
    if rest.len()
        != 2 + deletion_count
            .checked_mul(2)
            .ok_or(DecodeError::InvalidInitializationPacket)?
    {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    let deletions = rest[2..]
        .chunks_exact(2)
        .map(|bytes| u16::from_le_bytes([bytes[0], bytes[1]]))
        .collect();
    Ok(StatPanelRefresh {
        generation,
        panels,
        selected_panel,
        additions,
        deletions,
    })
}

/// Decode the capture-stable envelope of the `0x006a` stat-panel form.
/// Individual row values remain opaque beyond the proven row count.
pub fn decode_stat_panel_update(payload: &[u8]) -> Result<StatPanelUpdate<'_>, DecodeError> {
    if payload.len() < 26 || payload[..2] != [0x0f, 0x01] {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    let panel_count = usize::from(u16::from_le_bytes([payload[13], payload[14]]));
    let mut rest = &payload[15..];
    if panel_count > rest.len() {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    let mut panels = Vec::with_capacity(panel_count);
    for _ in 0..panel_count {
        let end = rest
            .iter()
            .position(|byte| *byte == 0)
            .ok_or(DecodeError::InvalidInitializationPacket)?;
        panels.push(&rest[..end]);
        rest = &rest[end + 1..];
    }
    if rest.len() < 13 {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    Ok(StatPanelUpdate {
        fixed_prefix: payload[..13].try_into().expect("length checked"),
        panels,
        control: rest[..11].try_into().expect("length checked"),
        row_count: u16::from_le_bytes([rest[11], rest[12]]),
        rows: &rest[13..],
    })
}

pub fn decode_stat_rows<'a>(update: &StatPanelUpdate<'a>) -> Result<Vec<StatRow<'a>>, DecodeError> {
    let (rows, rest) = decode_stat_row_prefix(update.rows, update.row_count)?;
    if rest.len() != 2 || u16::from_le_bytes([rest[0], rest[1]]) != 0 {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    Ok(rows)
}

fn decode_stat_row_prefix(
    input: &[u8],
    row_count: u16,
) -> Result<(Vec<StatRow<'_>>, &[u8]), DecodeError> {
    fn take_nul(input: &[u8]) -> Option<(&[u8], &[u8])> {
        let end = input.iter().position(|byte| *byte == 0)?;
        Some((&input[..end], &input[end + 1..]))
    }

    let mut rest = input;
    let row_count = usize::from(row_count);
    // The smallest row is empty-label NUL, null tag, and a two-byte row id.
    if row_count > rest.len() / 4 {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    let mut rows = Vec::with_capacity(row_count);
    for _ in 0..row_count {
        let (label, tail) = take_nul(rest).ok_or(DecodeError::InvalidInitializationPacket)?;
        let (&tag, tail) = tail
            .split_first()
            .ok_or(DecodeError::InvalidInitializationPacket)?;
        let (value, tail) = match tag {
            0 => (StatValue::Null, tail),
            6 => {
                let (text, tail) =
                    take_nul(tail).ok_or(DecodeError::InvalidInitializationPacket)?;
                (StatValue::Text(text), tail)
            }
            0x2a if tail.len() >= 4 => (
                StatValue::NumberBits(u32::from_le_bytes(
                    tail[..4].try_into().expect("length checked"),
                )),
                &tail[4..],
            ),
            1 if tail.len() >= 8 => (StatValue::ReferenceType1(&tail[..8]), &tail[8..]),
            3 if tail.len() >= 10 => (StatValue::ReferenceType3(&tail[..10]), &tail[10..]),
            _ => return Err(DecodeError::InvalidInitializationPacket),
        };
        if tail.len() < 2 {
            return Err(DecodeError::InvalidInitializationPacket);
        }
        rows.push(StatRow {
            label,
            value,
            row_id: u16::from_le_bytes([tail[0], tail[1]]),
        });
        rest = &tail[2..];
    }
    Ok((rows, rest))
}

/// Decode the capture-backed incremental stat form. The first byte is zero;
/// its generation gates application in the pinned receiver.
pub fn decode_stat_panel_delta(payload: &[u8]) -> Result<StatPanelDelta<'_>, DecodeError> {
    if payload.len() < 6 || payload[0] != 0 {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    let generation = payload[1];
    let addition_count = u16::from_le_bytes([payload[2], payload[3]]);
    let (additions, rest) = decode_stat_row_prefix(&payload[4..], addition_count)?;
    if rest.len() < 2 {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    let deletion_count = usize::from(u16::from_le_bytes([rest[0], rest[1]]));
    let deletion_bytes = deletion_count
        .checked_mul(2)
        .ok_or(DecodeError::InvalidInitializationPacket)?;
    if rest.len() != 2 + deletion_bytes {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    let deletions = rest[2..]
        .chunks_exact(2)
        .map(|word| u16::from_le_bytes([word[0], word[1]]))
        .collect();
    Ok(StatPanelDelta {
        generation,
        additions,
        deletions,
    })
}

/// Capture-backed, still opaque, response sent by 516.1687 immediately after
/// accepting the server handshake.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClientPhaseOne {
    pub sequence: u16,
    pub opaque_payload: Vec<u8>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClientPhaseOnePayload5161687 {
    pub opaque_prefix: [u8; 23],
    /// The sole varying four-byte region across the controlled desktop corpus.
    /// It is stable for repeated connections to the same world/capture group.
    pub world_scoped_word: u32,
    /// Sixteen bytes parsed from a persistent 32-hex-character client
    /// configuration value by the pinned Dream Seeker serializer.
    pub persistent_client_token: [u8; 16],
    pub opaque_post_token: u8,
    /// `0x16` on the retained non-guest builder path. Static control flow
    /// selects `0x1a` after `DungClient::IsGuest()`.
    pub identity_form: u8,
    pub opaque_trailer: [u8; 5],
}

/// Strongest consumer-side conclusion for the four-byte phase-one word.
/// Controlled zero, server-instance, and archived-world overrides were all
/// accepted by the unauthenticated target path without changing resource
/// selection; its higher-level purpose remains unknown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClientPhaseOneWorldWordEvidence5161687 {
    WorldScopedOpaqueNoInstanceOrResourceMatch,
}

pub const CLIENT_PHASE_ONE_WORLD_WORD_EVIDENCE_516_1687: ClientPhaseOneWorldWordEvidence5161687 =
    ClientPhaseOneWorldWordEvidence5161687::WorldScopedOpaqueNoInstanceOrResourceMatch;

/// Receiver-backed partition of the ordinary phase-one prefix.
///
/// A controlled headless matrix changed every byte independently. DreamDaemon
/// rejected changes to `proof_marker` and every byte of `proof` with reason 6,
/// while changing `trailing` was accepted. The positive authentication
/// algorithm and account namespace remain deliberately unnamed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClientPhaseOneCommonIdentityFields5161687 {
    pub proof_marker: u8,
    pub proof: [u8; 20],
    pub trailing: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClientPhaseOneCommonIdentityEvidence5161687 {
    PerByteReasonSixRejectionBoundary,
}

/// Algorithm-level conclusion from the bounded producer/consumer trace.
/// A fixed 20-byte buffer is not sufficient evidence for SHA-1 or any other
/// digest/signature construction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClientPhaseOneProofAlgorithmEvidence5161687 {
    /// The packet builder copies an already-decoded blob from the identity
    /// session object's pointer/length pair at offsets 0x44/0x48. No digest
    /// or signature transform is present on the packet-construction edge.
    ServiceSuppliedOpaqueBlobNoLocalTransformProven,
}

pub const CLIENT_PHASE_ONE_PROOF_ALGORITHM_EVIDENCE_516_1687:
    ClientPhaseOneProofAlgorithmEvidence5161687 =
    ClientPhaseOneProofAlgorithmEvidence5161687::ServiceSuppliedOpaqueBlobNoLocalTransformProven;

/// The only producer transform proven for the pinned client's 20-byte
/// phase-one proof: an already-decoded service response is forwarded without
/// a local hash, MAC, signature, or byte-order transform.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClientPhaseOneServiceProof5161687([u8; 20]);

impl ClientPhaseOneServiceProof5161687 {
    #[must_use]
    pub const fn from_service_response(bytes: [u8; 20]) -> Self {
        Self(bytes)
    }

    #[must_use]
    pub const fn into_packet_bytes(self) -> [u8; 20] {
        self.0
    }
}

pub const CLIENT_PHASE_ONE_COMMON_IDENTITY_EVIDENCE_516_1687:
    ClientPhaseOneCommonIdentityEvidence5161687 =
    ClientPhaseOneCommonIdentityEvidence5161687::PerByteReasonSixRejectionBoundary;

impl ClientPhaseOnePayload5161687 {
    /// Partition the fixed ordinary prefix after its leading empty-field NUL.
    /// Returns `None` for a losslessly constructed noncanonical leading field.
    #[must_use]
    pub fn common_identity_fields(&self) -> Option<ClientPhaseOneCommonIdentityFields5161687> {
        if self.opaque_prefix[0] != 0 {
            return None;
        }
        Some(ClientPhaseOneCommonIdentityFields5161687 {
            proof_marker: self.opaque_prefix[1],
            proof: self.opaque_prefix[2..22].try_into().expect("fixed slice"),
            trailing: self.opaque_prefix[22],
        })
    }

    /// Return the first serializer field inside the 23-byte prefix and the
    /// bytes after its NUL delimiter. The guest branch inserts its provider
    /// extension at exactly this boundary; neither byte slice has a proven
    /// account or credential meaning.
    pub fn prefix_field_boundary(&self) -> Option<(&[u8], &[u8])> {
        let delimiter = self.opaque_prefix.iter().position(|byte| *byte == 0)?;
        Some((
            &self.opaque_prefix[..delimiter],
            &self.opaque_prefix[delimiter + 1..],
        ))
    }

    /// Classify only the capture-invariant bytes after the persistent token.
    /// The serializer boundary is proven, but the individual byte meanings
    /// are not, so this deliberately exposes a profile rather than flags.
    pub fn suffix_profile(self) -> ClientPhaseOneSuffixProfile5161687 {
        if self.opaque_post_token == 0x47
            && self.identity_form == 0x16
            && self.opaque_trailer == [0; 5]
        {
            ClientPhaseOneSuffixProfile5161687::RetainedDesktopNonGuest
        } else {
            ClientPhaseOneSuffixProfile5161687::Other {
                post_token: self.opaque_post_token,
                identity_form: self.identity_form,
                trailer: self.opaque_trailer,
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClientPhaseOneSuffixProfile5161687 {
    RetainedDesktopNonGuest,
    Other {
        post_token: u8,
        identity_form: u8,
        trailer: [u8; 5],
    },
}

pub fn decode_client_phase_one_payload_516_1687(
    payload: &[u8],
) -> Result<ClientPhaseOnePayload5161687, DecodeError> {
    if payload.len() != 50 || payload[44] != 0x16 {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    Ok(ClientPhaseOnePayload5161687 {
        opaque_prefix: payload[..23].try_into().expect("length checked"),
        world_scoped_word: u32::from_le_bytes(payload[23..27].try_into().expect("length checked")),
        persistent_client_token: payload[27..43].try_into().expect("length checked"),
        opaque_post_token: payload[43],
        identity_form: payload[44],
        opaque_trailer: payload[45..].try_into().expect("length checked"),
    })
}

/// Encode the exact capture-backed 516.1687 phase-one body. The remaining
/// opaque regions intentionally have no identity/credential names.
pub fn encode_client_phase_one_payload_516_1687(value: ClientPhaseOnePayload5161687) -> [u8; 50] {
    let mut payload = [0; 50];
    payload[..23].copy_from_slice(&value.opaque_prefix);
    payload[23..27].copy_from_slice(&value.world_scoped_word.to_le_bytes());
    payload[27..43].copy_from_slice(&value.persistent_client_token);
    payload[43] = value.opaque_post_token;
    payload[44] = value.identity_form;
    payload[45..].copy_from_slice(&value.opaque_trailer);
    payload
}

/// Structurally proven guest-only extension emitted by the pinned desktop
/// serializer immediately after the first NUL-terminated phase-one field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClientPhaseOneGuestExtension5161687 {
    /// Decimal Steam account identifier returned by the active guest identity
    /// object. The serializer accepts the complete `u64` range.
    pub steam_account_id: u64,
    /// CRC word appended immediately before the guest identity selector. Its
    /// construction inputs are proven, but their higher-level purpose is not.
    pub identity_crc: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClientPhaseOneForm5161687 {
    NonGuest(ClientPhaseOnePayload5161687),
    GuestExtended {
        common: ClientPhaseOnePayload5161687,
        guest: ClientPhaseOneGuestExtension5161687,
    },
}

/// Server-side authorization class selected by the pinned phase-one form.
///
/// This deliberately does not claim that a structurally valid guest body is
/// authenticated. The pinned server applies a separate virtual guest-policy
/// gate before its account/certificate pipeline.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClientPhaseOneAuthorization5161687 {
    Ordinary,
    RequiresGuestAuthorization,
}

impl ClientPhaseOneForm5161687 {
    pub const fn authorization_class(self) -> ClientPhaseOneAuthorization5161687 {
        match self {
            Self::NonGuest(_) => ClientPhaseOneAuthorization5161687::Ordinary,
            Self::GuestExtended { .. } => {
                ClientPhaseOneAuthorization5161687::RequiresGuestAuthorization
            }
        }
    }
}

/// Decode both exact pinned 516.1687 phase-one serializer branches.
///
/// The guest insertion is `ff <u64 decimal>@steam\0`; the remaining bytes are
/// the same 50-byte body, with identity selector `0x1a` instead of `0x16`.
pub fn decode_client_phase_one_form_516_1687(
    payload: &[u8],
) -> Result<ClientPhaseOneForm5161687, DecodeError> {
    // Stock Dream Seeker prefixes the serialized identity body with 0x2f.
    // The older headless fixture supplied the already-unwrapped 50-byte body,
    // so accept both boundaries while keeping the inner decoder strict.
    let payload = payload.strip_prefix(&[0x2f]).unwrap_or(payload);
    if payload.len() == 50 {
        let common = decode_client_phase_one_payload_516_1687(payload)?;
        return Ok(ClientPhaseOneForm5161687::NonGuest(common));
    }

    let insertion = payload
        .iter()
        .take(23)
        .position(|byte| *byte == 0)
        .map(|at| at + 1)
        .ok_or(DecodeError::InvalidInitializationPacket)?;
    if payload.get(insertion) != Some(&0xff) {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    let extension_start = insertion + 1;
    let extension_end = payload[extension_start..]
        .iter()
        .position(|byte| *byte == 0)
        .map(|relative| extension_start + relative)
        .ok_or(DecodeError::InvalidInitializationPacket)?;
    let extension = &payload[extension_start..extension_end];
    let decimal = extension
        .strip_suffix(b"@steam")
        .ok_or(DecodeError::InvalidInitializationPacket)?;
    if decimal.is_empty()
        || decimal.len() > 20
        || decimal.iter().any(|byte| !byte.is_ascii_digit())
        || (decimal.len() > 1 && decimal[0] == b'0')
    {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    let decimal =
        std::str::from_utf8(decimal).map_err(|_| DecodeError::InvalidInitializationPacket)?;
    let steam_account_id = decimal
        .parse::<u64>()
        .map_err(|_| DecodeError::InvalidInitializationPacket)?;
    let suffix = extension_end + 1;
    if payload.len() - suffix + insertion != 54 {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    let mut collapsed = [0; 54];
    collapsed[..insertion].copy_from_slice(&payload[..insertion]);
    collapsed[insertion..].copy_from_slice(&payload[suffix..]);
    let mut canonical = [0; 50];
    canonical[..44].copy_from_slice(&collapsed[..44]);
    canonical[44..].copy_from_slice(&collapsed[48..]);
    if canonical[44] != 0x1a {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    // The legacy strict decoder intentionally rejects 0x1a, so decode the
    // now-proven common layout directly after enforcing its exact size.
    let common = ClientPhaseOnePayload5161687 {
        opaque_prefix: canonical[..23].try_into().expect("fixed array"),
        world_scoped_word: u32::from_le_bytes(canonical[23..27].try_into().expect("fixed array")),
        persistent_client_token: canonical[27..43].try_into().expect("fixed array"),
        opaque_post_token: canonical[43],
        identity_form: canonical[44],
        opaque_trailer: canonical[45..].try_into().expect("fixed array"),
    };
    Ok(ClientPhaseOneForm5161687::GuestExtended {
        common,
        guest: ClientPhaseOneGuestExtension5161687 {
            steam_account_id,
            identity_crc: u32::from_le_bytes(collapsed[44..48].try_into().expect("fixed array")),
        },
    })
}

pub fn encode_client_phase_one_form_516_1687(
    value: ClientPhaseOneForm5161687,
) -> Result<Vec<u8>, DecodeError> {
    match value {
        ClientPhaseOneForm5161687::NonGuest(common) => {
            if common.identity_form != 0x16 {
                return Err(DecodeError::InvalidInitializationPacket);
            }
            Ok(encode_client_phase_one_payload_516_1687(common).to_vec())
        }
        ClientPhaseOneForm5161687::GuestExtended { mut common, guest } => {
            common.identity_form = 0x1a;
            let canonical = encode_client_phase_one_payload_516_1687(common);
            let insertion = canonical[..23]
                .iter()
                .position(|byte| *byte == 0)
                .map(|at| at + 1)
                .ok_or(DecodeError::InvalidInitializationPacket)?;
            let identity = format!("{}@steam", guest.steam_account_id);
            let mut payload = Vec::with_capacity(52 + identity.len());
            payload.extend_from_slice(&canonical[..insertion]);
            payload.push(0xff);
            payload.extend_from_slice(identity.as_bytes());
            payload.push(0);
            payload.extend_from_slice(&canonical[insertion..44]);
            payload.extend_from_slice(&guest.identity_crc.to_le_bytes());
            payload.extend_from_slice(&canonical[44..]);
            Ok(payload)
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClientIdentityForm5161687 {
    NonGuest,
    GuestExtended,
    Unknown(u8),
}

impl ClientPhaseOnePayload5161687 {
    pub const fn identity_form(self) -> ClientIdentityForm5161687 {
        match self.identity_form {
            0x16 => ClientIdentityForm5161687::NonGuest,
            0x1a => ClientIdentityForm5161687::GuestExtended,
            value => ClientIdentityForm5161687::Unknown(value),
        }
    }
}

/// The first post-initialization acknowledgement observed from Dream Seeker.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClientPhaseTwoAck {
    pub sequence: u16,
    /// Opaque acknowledgement extension accepted by 516.1687. Controlled
    /// probes establish empty, one-byte, and 256-byte accepted forms.
    pub opaque_payload: Vec<u8>,
}

impl ClientPhaseTwoAck {
    pub fn payload_kind(&self) -> AcknowledgementPayloadKind<'_> {
        if self.opaque_payload.is_empty() {
            AcknowledgementPayloadKind::Canonical
        } else {
            AcknowledgementPayloadKind::IgnoredExtension(&self.opaque_payload)
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClientInitializationResponse {
    ViewReady {
        sequence: u16,
        opaque: [u8; 4],
    },
    InputState {
        sequence: u16,
        opaque: [u8; 2],
    },
    InitializationAck {
        sequence: u16,
        opaque_payload: Vec<u8>,
    },
}

impl ClientInitializationResponse {
    pub fn acknowledgement_payload_kind(&self) -> Option<AcknowledgementPayloadKind<'_>> {
        match self {
            Self::InitializationAck { opaque_payload, .. } if opaque_payload.is_empty() => {
                Some(AcknowledgementPayloadKind::Canonical)
            }
            Self::InitializationAck { opaque_payload, .. } => {
                Some(AcknowledgementPayloadKind::IgnoredExtension(opaque_payload))
            }
            Self::ViewReady { .. } | Self::InputState { .. } => None,
        }
    }
}

/// Canonical phase-two acknowledgement payload emitted by an ordinary 516.1687 client.
pub const fn encode_client_phase_two_ack_payload() -> [u8; 0] {
    []
}

/// Canonical final-initialization acknowledgement payload emitted by an ordinary 516.1687 client.
pub const fn encode_client_initialization_ack_payload() -> [u8; 0] {
    []
}

pub const RESOURCE_EXCHANGE_TYPE: u16 = 0x009f;
pub const LARGE_FRAME_TYPE: u16 = 0x00a0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LargeServerFrameHeader {
    pub packet_type: u16,
    /// Encoded payload bytes, including the trailing RUNSUB checksum.
    pub encoded_len: u32,
}

pub fn decode_large_server_frame_header(
    payload: &[u8],
) -> Result<LargeServerFrameHeader, DecodeError> {
    if payload.len() != 6 {
        return Err(DecodeError::InvalidEncryptedInteractiveFrame);
    }
    Ok(LargeServerFrameHeader {
        packet_type: u16::from_be_bytes(payload[..2].try_into().expect("length checked")),
        encoded_len: u32::from_be_bytes(payload[2..].try_into().expect("length checked")),
    })
}

/// Encode the 516.1687 extended-length server envelope used when the encoded
/// payload cannot fit in the ordinary 16-bit length field.
pub fn encode_large_server_frame(
    packet_type: u16,
    payload: &[u8],
    key: u32,
) -> Result<Vec<u8>, DecodeError> {
    let mut runsub = RunsubState::new(key, 0);
    let encoded = runsub.encrypt_message(payload);
    let encoded_len =
        u32::try_from(encoded.len()).map_err(|_| DecodeError::InvalidEncryptedInteractiveFrame)?;
    let mut frame = Vec::with_capacity(10 + encoded.len());
    frame.extend_from_slice(&LARGE_FRAME_TYPE.to_be_bytes());
    frame.extend_from_slice(&6_u16.to_be_bytes());
    frame.extend_from_slice(&packet_type.to_be_bytes());
    frame.extend_from_slice(&encoded_len.to_be_bytes());
    frame.extend_from_slice(&encoded);
    Ok(frame)
}

pub fn decode_large_server_frame(
    input: &[u8],
    key: u32,
    maximum: usize,
) -> Result<(u16, Vec<u8>, &[u8]), DecodeError> {
    if input.len() < 10 {
        return Err(DecodeError::Incomplete {
            needed: 10 - input.len(),
        });
    }
    if u16::from_be_bytes(input[..2].try_into().expect("length checked")) != LARGE_FRAME_TYPE
        || u16::from_be_bytes(input[2..4].try_into().expect("length checked")) != 6
    {
        return Err(DecodeError::InvalidEncryptedInteractiveFrame);
    }
    let header = decode_large_server_frame_header(&input[4..10])?;
    // `0x00a0` is an outer length escape, not an application packet. Allowing
    // it recursively would leave the inner bytes without another envelope
    // boundary and creates ambiguous, attacker-controlled nesting.
    if header.packet_type == LARGE_FRAME_TYPE {
        return Err(DecodeError::InvalidEncryptedInteractiveFrame);
    }
    let declared = usize::try_from(header.encoded_len)
        .map_err(|_| DecodeError::InvalidEncryptedInteractiveFrame)?;
    if declared > maximum {
        return Err(DecodeError::FrameTooLarge { declared, maximum });
    }
    let total = 10_usize
        .checked_add(declared)
        .ok_or(DecodeError::InvalidEncryptedInteractiveFrame)?;
    if input.len() < total {
        return Err(DecodeError::Incomplete {
            needed: total - input.len(),
        });
    }
    let mut runsub = RunsubState::new(key, 0);
    let plaintext = runsub.decrypt_message(&input[10..total])?;
    Ok((header.packet_type, plaintext, &input[total..]))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResourceTransferHeader {
    pub transfer_id: u32,
    pub sentinel: u32,
    pub part_index: u32,
    pub part_count: u32,
}

pub fn decode_resource_transfer_header(
    payload: &[u8],
) -> Result<ResourceTransferHeader, DecodeError> {
    if payload.len() < 16 {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    Ok(ResourceTransferHeader {
        transfer_id: u32::from_le_bytes(payload[0..4].try_into().expect("length checked")),
        sentinel: u32::from_le_bytes(payload[4..8].try_into().expect("length checked")),
        part_index: u32::from_le_bytes(payload[8..12].try_into().expect("length checked")),
        part_count: u32::from_le_bytes(payload[12..16].try_into().expect("length checked")),
    })
}

/// Cache-miss request observed for a single `browse_rsc()` resource. The two
/// sentinel/flag words remain named structurally until more variants exist.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResourceRequest {
    pub resource_id: u32,
    pub sentinel: u32,
    pub reserved_prefix: u8,
    pub part_index: u16,
    pub reserved_suffix: [u8; 2],
}

pub fn encode_resource_request_payload(request: ResourceRequest) -> Vec<u8> {
    request
        .encode_to_vec()
        .expect("ResourceRequest contains only fixed-width fields")
}

pub fn decode_resource_request(payload: &[u8]) -> Result<ResourceRequest, DecodeError> {
    ResourceRequest::decode_exact(payload).map_err(|_| DecodeError::InvalidInitializationPacket)
}

/// The client's 9-byte `0x009f` end of a transfer: the id, the sentinel and 2 when it received the parts, or 1 when it
/// already had the file and pulls nothing (DreamDaemon's FluffStation capture: `89b4d6a0 ffffffff 01` for the cached
/// `typing_indicator.html` of an `output(file, control)`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResourceComplete {
    pub resource_id: u32,
    pub cached: bool,
}

pub fn decode_resource_complete(payload: &[u8]) -> Result<ResourceComplete, DecodeError> {
    if payload.len() != 9 || payload[4..8] != u32::MAX.to_le_bytes() || !matches!(payload[8], 1 | 2) {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    Ok(ResourceComplete {
        resource_id: u32::from_le_bytes(payload[..4].try_into().expect("length checked")),
        cached: payload[8] == 1,
    })
}

/// The five-byte `0x000e` cache advertisement form isolated by hit/miss
/// captures: one little-endian resource id and a trailing opaque byte.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResourceCacheAdvertisement {
    pub resource_id: u32,
    /// The `.rsc` entry type byte: 0 for text and 6 for the controlled PNG.
    pub resource_type: u8,
}

pub fn decode_single_resource_cache_entry(
    payload: &[u8],
) -> Result<ResourceCacheAdvertisement, DecodeError> {
    if payload.len() != 5 {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    Ok(ResourceCacheAdvertisement {
        resource_id: u32::from_le_bytes(payload[..4].try_into().expect("length checked")),
        resource_type: payload[4],
    })
}

pub fn encode_single_resource_cache_entry(entry: ResourceCacheAdvertisement) -> [u8; 5] {
    let mut payload = [0; 5];
    payload[..4].copy_from_slice(&entry.resource_id.to_le_bytes());
    payload[4] = entry.resource_type;
    payload
}

/// `0x000e` is a packed sequence of fixed-width resource advertisements. A
/// headless two-resource official-world capture emitted both five-byte entries
/// in `browse_rsc()` registration order, with no count prefix or terminator.
pub fn decode_resource_cache_advertisements(
    payload: &[u8],
) -> Result<Vec<ResourceCacheAdvertisement>, DecodeError> {
    if !payload.len().is_multiple_of(5) {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    payload
        .chunks_exact(5)
        .map(decode_single_resource_cache_entry)
        .collect()
}

pub fn encode_resource_cache_advertisements(entries: &[ResourceCacheAdvertisement]) -> Vec<u8> {
    let mut payload = Vec::with_capacity(entries.len() * 5);
    for &entry in entries {
        payload.extend_from_slice(&encode_single_resource_cache_entry(entry));
    }
    payload
}

/// Encode the metadata half of the two-frame resource response isolated in the
/// 516.1687 `browse_rsc()` cache-miss capture. The fixed words are preserved
/// capture-backed until larger and differently named samples identify them.
pub fn encode_resource_metadata_payload(
    resource_id: u32,
    filename: &str,
    content_len: u32,
) -> Result<Vec<u8>, DecodeError> {
    encode_plain_resource_metadata(ResourceMetadata {
        resource_id,
        sentinel: u32::MAX,
        part_index: 0,
        part_count: 2,
        metadata_kind: 1,
        content_len,
        resource_type: 0,
        filename,
        action: RESOURCE_ACTION_LOAD_RSC,
    })
}

/// The action of a resource the client stores in its cache (`browse_rsc()`, a selection).
pub const RESOURCE_ACTION_LOAD_RSC: &str = "##action=load_rsc";
/// The action prefix of `output(file, control)`: DreamDaemon names the control after it (`##action=output_file;window=commandbar_spy`).
pub const RESOURCE_ACTION_OUTPUT_FILE: &str = "##action=output_file;window=";

/// Plain (uncompressed, one content part) metadata: the header, kind 1, the content length, the resource type (`0x86` for a
/// transformed PNG in DreamDaemon's probe capture, 0 for a text file), the name and the action.
pub fn encode_plain_resource_metadata(metadata: ResourceMetadata<'_>) -> Result<Vec<u8>, DecodeError> {
    if metadata.filename.as_bytes().contains(&0) || metadata.action.as_bytes().contains(&0) {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    let mut payload = Vec::with_capacity(26 + metadata.filename.len() + metadata.action.len());
    payload.extend_from_slice(&metadata.resource_id.to_le_bytes());
    payload.extend_from_slice(&metadata.sentinel.to_le_bytes());
    payload.extend_from_slice(&metadata.part_index.to_le_bytes());
    payload.extend_from_slice(&metadata.part_count.to_le_bytes());
    payload.push(metadata.metadata_kind);
    // Differential v1/v4 captures prove this is the resource byte length, not
    // the length of the metadata strings (the v1 values merely coincided).
    payload.extend_from_slice(&metadata.content_len.to_le_bytes());
    payload.push(metadata.resource_type);
    payload.extend_from_slice(metadata.filename.as_bytes());
    payload.push(0);
    payload.extend_from_slice(metadata.action.as_bytes());
    payload.extend_from_slice(&[0, 0]);
    Ok(payload)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResourceMetadata<'a> {
    pub resource_id: u32,
    pub sentinel: u32,
    pub part_index: u32,
    pub part_count: u32,
    pub metadata_kind: u8,
    pub content_len: u32,
    pub resource_type: u8,
    pub filename: &'a str,
    pub action: &'a str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CompressedResourceMetadata<'a> {
    pub header: ResourceTransferHeader,
    pub metadata_kind: u8,
    pub uncompressed_len: u32,
    pub namespace: &'a str,
    pub action: &'a str,
    pub compression: u8,
    pub compressed_len: u32,
}

pub const RESOURCE_COMPRESSED_CHUNK_MAX: usize = 0x7fe00;

pub fn encode_compressed_resource_metadata_payload(
    transfer_id: u32,
    part_count: u32,
    uncompressed_len: u32,
    namespace: &str,
    compressed_len: u32,
) -> Result<Vec<u8>, DecodeError> {
    let namespace_len = namespace
        .len()
        .checked_add(1)
        .and_then(|len| u8::try_from(len).ok())
        .ok_or(DecodeError::InvalidInitializationPacket)?;
    let mut payload = Vec::with_capacity(34 + namespace.len());
    payload.extend_from_slice(&transfer_id.to_le_bytes());
    payload.extend_from_slice(&u32::MAX.to_le_bytes());
    payload.extend_from_slice(&0_u32.to_le_bytes());
    payload.extend_from_slice(&part_count.to_le_bytes());
    payload.push(1);
    payload.extend_from_slice(&uncompressed_len.to_le_bytes());
    payload.push(namespace_len);
    payload.extend_from_slice(namespace.as_bytes());
    payload.push(0);
    payload.extend_from_slice(b"##action=load_rsc\0");
    payload.push(1);
    payload.extend_from_slice(&compressed_len.to_le_bytes());
    Ok(payload)
}

pub fn encode_compressed_resource_part_payload(
    transfer_id: u32,
    part_index: u32,
    part_count: u32,
    content: &[u8],
) -> Vec<u8> {
    let mut payload = Vec::with_capacity(20 + content.len());
    payload.extend_from_slice(&transfer_id.to_le_bytes());
    payload.extend_from_slice(&u32::MAX.to_le_bytes());
    payload.extend_from_slice(&part_index.to_le_bytes());
    payload.extend_from_slice(&part_count.to_le_bytes());
    payload.extend_from_slice(&0_u32.to_le_bytes());
    payload.extend_from_slice(content);
    payload
}

/// Exact placeholder `0x009f` body observed when resource exchange is sent
/// before phase-one initialization. Its semantic purpose remains unknown.
pub const EARLY_RESOURCE_PLACEHOLDER_PAYLOAD: [u8; 25] = [
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
];

pub fn decode_early_resource_placeholder(payload: &[u8]) -> Result<(), DecodeError> {
    if payload == EARLY_RESOURCE_PLACEHOLDER_PAYLOAD {
        Ok(())
    } else {
        Err(DecodeError::InvalidInitializationPacket)
    }
}

/// One entry in the resource bundle produced by DreamDaemon and carried inside
/// the decompressed large-resource transfer. This framing also describes the
/// controlled compiler `.rsc` fixtures, while the type, id, and content bytes
/// may be transformed on the wire and are deliberately retained verbatim.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResourceBundleEntry<'a> {
    pub outer_kind: u8,
    pub resource_type: u8,
    pub resource_id: u32,
    pub opaque_words: [u32; 2],
    pub content_len: u32,
    pub name: &'a str,
    pub content: &'a [u8],
}

impl ResourceBundleEntry<'_> {
    /// Both controlled binary resources set bit 7 in DreamDaemon's bundle
    /// while preserving the compiler type in the low seven bits (PNG 6->0x86,
    /// DMI 3->0x83). This reports that observed transformed form.
    pub const fn is_transformed(&self) -> bool {
        self.resource_type & 0x80 != 0
    }

    pub const fn base_resource_type(&self) -> u8 {
        self.resource_type & 0x7f
    }
}

pub fn decode_resource_bundle_entry(
    input: &[u8],
) -> Result<(ResourceBundleEntry<'_>, &[u8]), DecodeError> {
    if input.len() < 22 {
        return Err(DecodeError::Incomplete {
            needed: 22 - input.len(),
        });
    }
    let body_len = u32::from_le_bytes(input[..4].try_into().expect("length checked")) as usize;
    let total = 5_usize
        .checked_add(body_len)
        .ok_or(DecodeError::InvalidInitializationPacket)?;
    if input.len() < total {
        return Err(DecodeError::Incomplete {
            needed: total - input.len(),
        });
    }
    let entry = &input[..total];
    let content_len =
        u32::from_le_bytes(entry[18..22].try_into().expect("length checked")) as usize;
    let name_end = entry[22..]
        .iter()
        .position(|&byte| byte == 0)
        .map(|offset| offset + 22)
        .ok_or(DecodeError::InvalidInitializationPacket)?;
    let content_start = name_end + 1;
    if total - content_start != content_len {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    Ok((
        ResourceBundleEntry {
            outer_kind: entry[4],
            resource_type: entry[5],
            resource_id: u32::from_le_bytes(entry[6..10].try_into().expect("length checked")),
            opaque_words: [
                u32::from_le_bytes(entry[10..14].try_into().expect("length checked")),
                u32::from_le_bytes(entry[14..18].try_into().expect("length checked")),
            ],
            content_len: content_len as u32,
            name: std::str::from_utf8(&entry[22..name_end])
                .map_err(|_| DecodeError::InvalidInitializationPacket)?,
            content: &entry[content_start..],
        },
        &input[total..],
    ))
}

pub fn decode_resource_bundle(input: &[u8]) -> Result<Vec<ResourceBundleEntry<'_>>, DecodeError> {
    let mut tail = input;
    let mut entries = Vec::new();
    while !tail.is_empty() {
        let (entry, next) = decode_resource_bundle_entry(tail)?;
        entries.push(entry);
        tail = next;
    }
    Ok(entries)
}

pub fn encode_resource_bundle_entry(
    entry: ResourceBundleEntry<'_>,
) -> Result<Vec<u8>, DecodeError> {
    if entry.name.as_bytes().contains(&0) || entry.content.len() != entry.content_len as usize {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    let body_len = 18_usize
        .checked_add(entry.name.len())
        .and_then(|value| value.checked_add(entry.content.len()))
        .ok_or(DecodeError::InvalidInitializationPacket)?;
    let body_len = u32::try_from(body_len).map_err(|_| DecodeError::InvalidInitializationPacket)?;
    let mut output = Vec::with_capacity(5 + body_len as usize);
    output.extend_from_slice(&body_len.to_le_bytes());
    output.push(entry.outer_kind);
    output.push(entry.resource_type);
    output.extend_from_slice(&entry.resource_id.to_le_bytes());
    for word in entry.opaque_words {
        output.extend_from_slice(&word.to_le_bytes());
    }
    output.extend_from_slice(&entry.content_len.to_le_bytes());
    output.extend_from_slice(entry.name.as_bytes());
    output.push(0);
    output.extend_from_slice(entry.content);
    Ok(output)
}

pub fn decode_compressed_resource_metadata_payload(
    payload: &[u8],
) -> Result<CompressedResourceMetadata<'_>, DecodeError> {
    if payload.len() < 28 || payload[16] != 1 {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    let namespace_region_len = payload[21] as usize;
    if namespace_region_len == 0 || payload.len() < 22 + namespace_region_len + 1 + 5 {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    let namespace_region = &payload[22..22 + namespace_region_len];
    let namespace = namespace_region
        .strip_suffix(&[0])
        .ok_or(DecodeError::InvalidInitializationPacket)?;
    let action_start = 22 + namespace_region_len;
    let action_end = payload[action_start..]
        .iter()
        .position(|&byte| byte == 0)
        .map(|offset| offset + action_start)
        .ok_or(DecodeError::InvalidInitializationPacket)?;
    if action_end + 6 != payload.len() {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    Ok(CompressedResourceMetadata {
        header: decode_resource_transfer_header(payload)?,
        metadata_kind: payload[16],
        uncompressed_len: u32::from_le_bytes(payload[17..21].try_into().expect("length checked")),
        namespace: std::str::from_utf8(namespace)
            .map_err(|_| DecodeError::InvalidInitializationPacket)?,
        action: std::str::from_utf8(&payload[action_start..action_end])
            .map_err(|_| DecodeError::InvalidInitializationPacket)?,
        compression: payload[action_end + 1],
        compressed_len: u32::from_le_bytes(
            payload[action_end + 2..]
                .try_into()
                .expect("length checked"),
        ),
    })
}

pub fn decode_resource_metadata_payload(
    payload: &[u8],
) -> Result<ResourceMetadata<'_>, DecodeError> {
    if payload.len() < 24 || payload[16] != 1 || !payload.ends_with(&[0, 0]) {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    let filename_end = payload[22..]
        .iter()
        .position(|&byte| byte == 0)
        .map(|offset| offset + 22)
        .ok_or(DecodeError::InvalidInitializationPacket)?;
    let action_start = filename_end + 1;
    let action_end = payload.len() - 2;
    if action_start > action_end || payload[action_start..action_end].contains(&0) {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    Ok(ResourceMetadata {
        resource_id: u32::from_le_bytes(payload[0..4].try_into().expect("length checked")),
        sentinel: u32::from_le_bytes(payload[4..8].try_into().expect("length checked")),
        part_index: u32::from_le_bytes(payload[8..12].try_into().expect("length checked")),
        part_count: u32::from_le_bytes(payload[12..16].try_into().expect("length checked")),
        metadata_kind: payload[16],
        content_len: u32::from_le_bytes(payload[17..21].try_into().expect("length checked")),
        resource_type: payload[21],
        filename: std::str::from_utf8(&payload[22..filename_end])
            .map_err(|_| DecodeError::InvalidInitializationPacket)?,
        action: std::str::from_utf8(&payload[action_start..action_end])
            .map_err(|_| DecodeError::InvalidInitializationPacket)?,
    })
}

pub fn encode_resource_content_payload(resource_id: u32, content: &[u8]) -> Vec<u8> {
    let mut payload = Vec::with_capacity(20 + content.len());
    payload.extend_from_slice(&resource_id.to_le_bytes());
    payload.extend_from_slice(&u32::MAX.to_le_bytes());
    payload.extend_from_slice(&1_u32.to_le_bytes());
    payload.extend_from_slice(&2_u32.to_le_bytes());
    payload.extend_from_slice(&0_u32.to_le_bytes());
    payload.extend_from_slice(content);
    payload
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResourceContent<'a> {
    pub resource_id: u32,
    pub sentinel: u32,
    pub part_index: u32,
    pub part_count: u32,
    pub opaque_word: u32,
    pub content: &'a [u8],
}

pub fn decode_resource_content_payload(payload: &[u8]) -> Result<ResourceContent<'_>, DecodeError> {
    if payload.len() < 20 {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    Ok(ResourceContent {
        resource_id: u32::from_le_bytes(payload[0..4].try_into().expect("length checked")),
        sentinel: u32::from_le_bytes(payload[4..8].try_into().expect("length checked")),
        part_index: u32::from_le_bytes(payload[8..12].try_into().expect("length checked")),
        part_count: u32::from_le_bytes(payload[12..16].try_into().expect("length checked")),
        opaque_word: u32::from_le_bytes(payload[16..20].try_into().expect("length checked")),
        content: &payload[20..],
    })
}

pub fn decode_client_initialization_response<'a>(
    input: &'a [u8],
    key: u32,
    maximum: usize,
    sequences: &mut ClientSequenceState,
) -> Result<(ClientInitializationResponse, &'a [u8]), DecodeError> {
    let (sequence, kind, payload, tail) = decode_encrypted_client_frame(input, key, maximum)?;
    sequences.validate_and_advance(sequence)?;
    let response = match kind {
        CLIENT_VIEW_READY_TYPE if payload.len() == 4 => ClientInitializationResponse::ViewReady {
            sequence,
            opaque: payload.try_into().expect("length checked"),
        },
        CLIENT_INPUT_STATE_TYPE if payload.len() == 2 => ClientInitializationResponse::InputState {
            sequence,
            opaque: payload.try_into().expect("length checked"),
        },
        CLIENT_INITIALIZATION_ACK_TYPE => ClientInitializationResponse::InitializationAck {
            sequence,
            opaque_payload: decode_client_acknowledgement(&payload)?
                .ignored_extension
                .to_vec(),
        },
        _ => return Err(DecodeError::InvalidInitializationPacket),
    };
    Ok((response, tail))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClientSequenceState {
    expected: u16,
}

impl ClientSequenceState {
    pub const fn new(first: u16) -> Self {
        Self { expected: first }
    }
    pub const fn expected(self) -> u16 {
        self.expected
    }

    pub fn validate_and_advance(&mut self, received: u16) -> Result<(), DecodeError> {
        if received != self.expected {
            return Err(DecodeError::InvalidEncryptedInteractiveFrame);
        }
        self.expected = advance_interactive_sequence(self.expected);
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RegisteredVerb<'a> {
    pub index: u16,
    pub name: &'a str,
    /// Undecoded metadata following the NUL-terminated name.
    pub metadata: &'a [u8],
}

pub fn decode_registered_verb(payload: &[u8]) -> Result<RegisteredVerb<'_>, DecodeError> {
    if payload.len() < 3 {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    let name_end = payload[2..]
        .iter()
        .position(|&byte| byte == 0)
        .map(|offset| offset + 2)
        .ok_or(DecodeError::InvalidInitializationPacket)?;
    let name = std::str::from_utf8(&payload[2..name_end])
        .map_err(|_| DecodeError::InvalidInitializationPacket)?;
    Ok(RegisteredVerb {
        index: u16::from_le_bytes([payload[0], payload[1]]),
        name,
        metadata: &payload[name_end + 1..],
    })
}

pub fn encode_registered_verb_payload(
    index: u16,
    name: &str,
    metadata: &[u8],
) -> Result<Vec<u8>, DecodeError> {
    if name.as_bytes().contains(&0) {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    let mut payload = Vec::with_capacity(3 + name.len() + metadata.len());
    payload.extend_from_slice(&index.to_le_bytes());
    payload.extend_from_slice(name.as_bytes());
    payload.push(0);
    payload.extend_from_slice(metadata);
    Ok(payload)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RegisteredVerbMetadata<'a> {
    pub description: &'a str,
    pub category: &'a str,
    pub flags_and_arguments: &'a [u8],
}

pub fn decode_registered_verb_metadata(
    metadata: &[u8],
) -> Result<RegisteredVerbMetadata<'_>, DecodeError> {
    let description_end = metadata
        .iter()
        .position(|&byte| byte == 0)
        .ok_or(DecodeError::InvalidInitializationPacket)?;
    let category_start = description_end + 1;
    let category_end = metadata[category_start..]
        .iter()
        .position(|&byte| byte == 0)
        .map(|offset| offset + category_start)
        .ok_or(DecodeError::InvalidInitializationPacket)?;
    Ok(RegisteredVerbMetadata {
        description: std::str::from_utf8(&metadata[..description_end])
            .map_err(|_| DecodeError::InvalidInitializationPacket)?,
        category: std::str::from_utf8(&metadata[category_start..category_end])
            .map_err(|_| DecodeError::InvalidInitializationPacket)?,
        flags_and_arguments: &metadata[category_end + 1..],
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OrdinaryVerbTail<'a> {
    pub sentinel: u16,
    pub flags: u8,
    pub argument_count: u8,
    pub argument_descriptors: &'a [u8],
}

/// Receiver-level source selector derived from the ordinary verb flag byte.
///
/// The pinned receiver produces these signed values. Their DM-language labels
/// have not been established, so the names deliberately describe the wire
/// result rather than guessing a user-visible meaning.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VerbSourceMode {
    Neutral,
    Negative,
    Positive,
    Other(i8),
}

impl VerbSourceMode {
    pub const fn from_wire(value: i8) -> Self {
        match value {
            0 => Self::Neutral,
            -1 => Self::Negative,
            1 => Self::Positive,
            other => Self::Other(other),
        }
    }

    pub const fn to_wire(self) -> i8 {
        match self {
            Self::Neutral => 0,
            Self::Negative => -1,
            Self::Positive => 1,
            Self::Other(value) => value,
        }
    }
}

impl OrdinaryVerbTail<'_> {
    pub const fn hidden(self) -> bool {
        self.flags & 0x01 != 0
    }

    pub const fn popup_disabled(self) -> bool {
        self.flags & 0x40 != 0
    }

    /// Receiver-derived signed source mode stored by the client.
    pub const fn source_mode(self) -> i8 {
        if self.flags & 0x08 == 0 {
            0
        } else if self.flags & 0x10 != 0 {
            1
        } else {
            -1
        }
    }

    pub const fn source(self) -> VerbSourceMode {
        VerbSourceMode::from_wire(self.source_mode())
    }
}

pub fn decode_ordinary_verb_tail(tail: &[u8]) -> Result<OrdinaryVerbTail<'_>, DecodeError> {
    if tail.len() < 4 || tail[..2] != [0xff, 0] || tail[3] > 16 || tail[2] & 0x80 != 0 {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    Ok(OrdinaryVerbTail {
        sentinel: u16::from_le_bytes([tail[0], tail[1]]),
        flags: tail[2],
        argument_count: tail[3],
        argument_descriptors: &tail[4..],
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FixedVerbArgumentDescriptor {
    pub input_flags: u32,
    pub descriptor_flags: u8,
    pub source_metadata: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VerbInputClass {
    ChoiceList,
    Reference,
    Text,
    Number,
    File,
    Message,
    Color,
    Other(u32),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VerbDescriptorProfile {
    /// The descriptor pair observed on scalar/reference arguments.
    Standard,
    /// The descriptor pair observed on a choice-list argument.
    ChoiceList,
    Other {
        descriptor_flags: u8,
        source_metadata: u8,
    },
}

impl FixedVerbArgumentDescriptor {
    pub const fn nullable(self) -> bool {
        self.input_flags & 0x80 != 0
    }

    /// Classifies the capture- and receiver-backed input bits after removing
    /// the independently meaningful nullable bit.
    pub const fn input_class(self) -> VerbInputClass {
        match self.input_flags & !0x80 {
            0 => VerbInputClass::ChoiceList,
            0x01 => VerbInputClass::Reference,
            0x04 => VerbInputClass::Text,
            0x08 => VerbInputClass::Number,
            0x10 => VerbInputClass::File,
            0x0800 => VerbInputClass::Message,
            0x0002_0000 => VerbInputClass::Color,
            other => VerbInputClass::Other(other),
        }
    }

    pub const fn profile(self) -> VerbDescriptorProfile {
        match (self.descriptor_flags, self.source_metadata) {
            (0x7d, 0x01) => VerbDescriptorProfile::Standard,
            (0, 0x40) => VerbDescriptorProfile::ChoiceList,
            (descriptor_flags, source_metadata) => VerbDescriptorProfile::Other {
                descriptor_flags,
                source_metadata,
            },
        }
    }
}

pub fn decode_fixed_verb_arguments(
    tail: OrdinaryVerbTail<'_>,
) -> Result<Vec<FixedVerbArgumentDescriptor>, DecodeError> {
    if tail.argument_descriptors.len() != usize::from(tail.argument_count) * 6 {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    Ok(tail
        .argument_descriptors
        .chunks_exact(6)
        .map(|descriptor| FixedVerbArgumentDescriptor {
            input_flags: u32::from_le_bytes(descriptor[..4].try_into().expect("chunk length")),
            descriptor_flags: descriptor[4],
            source_metadata: descriptor[5],
        })
        .collect())
}

pub fn encode_ordinary_verb_tail(
    flags: u8,
    arguments: &[FixedVerbArgumentDescriptor],
) -> Result<Vec<u8>, DecodeError> {
    if flags & 0x80 != 0 || arguments.len() > 16 {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    let mut out = Vec::with_capacity(4 + arguments.len() * 6);
    out.extend_from_slice(&[0xff, 0, flags, arguments.len() as u8]);
    for argument in arguments {
        out.extend_from_slice(&argument.input_flags.to_le_bytes());
        out.push(argument.descriptor_flags);
        out.push(argument.source_metadata);
    }
    Ok(out)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InstantVerbTail {
    pub sentinel: u16,
    pub extended_flags: u32,
    pub source_mode: i8,
    pub argument_count: u8,
}

impl InstantVerbTail {
    pub const fn source(self) -> VerbSourceMode {
        VerbSourceMode::from_wire(self.source_mode)
    }
}

pub fn decode_instant_verb_tail(tail: &[u8]) -> Result<InstantVerbTail, DecodeError> {
    if tail.len() != 9 || tail[..4] != [0xff, 0, 0x80, 0x84] {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    Ok(InstantVerbTail {
        sentinel: u16::from_le_bytes([tail[0], tail[1]]),
        extended_flags: u32::from_le_bytes(tail[3..7].try_into().expect("length checked")),
        source_mode: tail[7] as i8,
        argument_count: tail[8],
    })
}

pub fn encode_instant_verb_tail(value: InstantVerbTail) -> Result<[u8; 9], DecodeError> {
    if value.sentinel != 0xff
        || value.argument_count > 16
        || value.extended_flags.to_le_bytes()[0] != 0x84
    {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    let flags = value.extended_flags.to_le_bytes();
    Ok([
        0xff,
        0,
        0x80,
        flags[0],
        flags[1],
        flags[2],
        flags[3],
        value.source_mode as u8,
        value.argument_count,
    ])
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegisteredVerbTail<'a> {
    Ordinary(OrdinaryVerbTail<'a>),
    Instant(InstantVerbTail),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RegisteredVerbDeclaration<'a> {
    pub index: u16,
    pub name: &'a str,
    pub description: &'a str,
    pub category: &'a str,
    pub tail: RegisteredVerbTail<'a>,
}

pub fn decode_registered_verb_declaration(
    payload: &[u8],
) -> Result<RegisteredVerbDeclaration<'_>, DecodeError> {
    let verb = decode_registered_verb(payload)?;
    let metadata = decode_registered_verb_metadata(verb.metadata)?;
    let tail = if metadata.flags_and_arguments.get(2).copied().unwrap_or(0) & 0x80 != 0 {
        RegisteredVerbTail::Instant(decode_instant_verb_tail(metadata.flags_and_arguments)?)
    } else {
        let ordinary = decode_ordinary_verb_tail(metadata.flags_and_arguments)?;
        decode_fixed_verb_arguments(ordinary)?;
        RegisteredVerbTail::Ordinary(ordinary)
    };
    Ok(RegisteredVerbDeclaration {
        index: verb.index,
        name: verb.name,
        description: metadata.description,
        category: metadata.category,
        tail,
    })
}

pub fn encode_registered_verb_declaration(
    value: RegisteredVerbDeclaration<'_>,
) -> Result<Vec<u8>, DecodeError> {
    if [value.name, value.description, value.category]
        .iter()
        .any(|text| text.as_bytes().contains(&0))
    {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    let tail = match value.tail {
        RegisteredVerbTail::Ordinary(tail) => {
            let arguments = decode_fixed_verb_arguments(tail)?;
            encode_ordinary_verb_tail(tail.flags, &arguments)?
        }
        RegisteredVerbTail::Instant(tail) => encode_instant_verb_tail(tail)?.to_vec(),
    };
    let mut metadata =
        Vec::with_capacity(value.description.len() + value.category.len() + tail.len() + 2);
    metadata.extend_from_slice(value.description.as_bytes());
    metadata.push(0);
    metadata.extend_from_slice(value.category.as_bytes());
    metadata.push(0);
    metadata.extend_from_slice(&tail);
    encode_registered_verb_payload(value.index, value.name, &metadata)
}

pub fn decode_appearance_verb_membership(core_data: &[u8]) -> Result<Vec<u16>, DecodeError> {
    let marker = [1, 0xff, 0xff, 0, 0];
    let start = core_data
        .windows(marker.len())
        .position(|window| window == marker)
        .map(|offset| offset + marker.len())
        .ok_or(DecodeError::InvalidInitializationPacket)?;
    if core_data.len() < start + 2 {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    let count = u16::from_le_bytes([core_data[start], core_data[start + 1]]) as usize;
    let list_start = start + 2;
    let list_end = list_start + count * 2;
    if core_data.len() < list_end {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    Ok(core_data[list_start..list_end]
        .chunks_exact(2)
        .map(|word| u16::from_le_bytes([word[0], word[1]]))
        .collect())
}

pub const DEFAULT_MAX_INCOMING_TEXT_LEN: usize = 16 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IncomingText<'a> {
    pub bytes: &'a [u8],
}

impl<'a> IncomingText<'a> {
    pub fn utf8(self) -> Option<&'a str> {
        std::str::from_utf8(self.bytes).ok()
    }

    pub fn contains_markup_delimiter(self) -> bool {
        self.bytes
            .iter()
            .any(|byte| matches!(byte, b'<' | b'>' | b'&'))
    }

    pub fn contains_control_bytes(self) -> bool {
        self.bytes
            .iter()
            .any(|byte| *byte < 0x20 && !matches!(byte, b'\n' | b'\r' | b'\t'))
    }
}

pub fn decode_incoming_text(payload: &[u8]) -> Result<IncomingText<'_>, DecodeError> {
    decode_incoming_text_with_limit(payload, DEFAULT_MAX_INCOMING_TEXT_LEN)
}

pub fn decode_incoming_text_with_limit(
    payload: &[u8],
    maximum: usize,
) -> Result<IncomingText<'_>, DecodeError> {
    let text = payload
        .strip_suffix(&[0])
        .ok_or(DecodeError::InvalidInitializationPacket)?;
    if text.len() > maximum || text.contains(&0) {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    Ok(IncomingText { bytes: text })
}

pub fn encode_incoming_text_payload(text: IncomingText<'_>) -> Result<Vec<u8>, DecodeError> {
    if text.bytes.len() > DEFAULT_MAX_INCOMING_TEXT_LEN || text.bytes.contains(&0) {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    let mut payload = Vec::with_capacity(text.bytes.len() + 1);
    payload.extend_from_slice(text.bytes);
    payload.push(0);
    Ok(payload)
}

/// The observed desktop-client cache-list and phase-completion payloads are
/// empty. Rejecting non-empty data avoids assigning semantics to WebClient or
/// other version variants.
pub fn decode_empty_initialization_payload(payload: &[u8]) -> Result<(), DecodeError> {
    if payload.is_empty() {
        Ok(())
    } else {
        Err(DecodeError::InvalidInitializationPacket)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ServerInformation<'a> {
    pub world_name: &'a str,
    /// Fields after the first NUL remain opaque pending differential captures.
    pub opaque_tail: &'a [u8],
}

/// Fully validated target-specific view of server `0x0072`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ServerInformation5161687<'a> {
    pub world_name: &'a str,
    pub tail: ServerInformationTail5161687<'a>,
    pub remainder: ServerInformationRemainder5161687<'a>,
}

impl ServerInformation5161687<'_> {
    /// The pinned generator masks its process-scoped result to 31 bits.
    pub const fn instance_word_is_generator_shaped(self) -> bool {
        self.tail.instance_word <= 0x7fff_ffff
    }
}

/// Stable structural prefix of the bytes following the world name in all
/// controlled 516.1687 `0x0072` captures.
///
/// `instance_word` is deliberately named by observed lifetime rather than
/// guessed purpose: it stayed fixed across repeated connections to one
/// DreamDaemon world instance while every handshake value changed, and differs
/// across independently launched official worlds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ServerInformationTail5161687<'a> {
    pub marker: [u8; 2],
    pub status: &'a str,
    pub reserved_zeros: [u8; 9],
    pub instance_word: u32,
    pub opaque_remainder: &'a [u8],
}

/// Exact structural decomposition of the variable-length suffix. With an
/// unset `world.hub` it is 60 bytes; configured hubs lengthen it by their byte
/// length. Names remain encoding-level until each field can be varied.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ServerInformationRemainder5161687<'a> {
    /// Target-format discriminator observed as `1` in every retained capture.
    pub format: u8,
    /// Exact caller-supplied `world.hub` value. An unset hub is encoded as an
    /// empty NUL-terminated string; it is independent of the interface token.
    pub world_hub: &'a str,
    pub reserved_zero: u8,
    pub interface_name: &'a str,
    pub marker: [u8; 2],
    pub reserved_zeros: [u8; 6],
    pub opaque_word: u32,
    pub token: &'a str,
    /// Binary value represented by the observed lowercase 32-hex token.
    pub token_bytes: [u8; 16],
    pub suffix: [u8; 4],
}

/// Token emitted by every captured 516.1687 server using the built-in
/// `default` interface. It is a compatibility constant, not a derived session
/// secret: its generation inputs remain unproven.
pub const PINNED_DEFAULT_INTERFACE_TOKEN_516_1687: &str = "c2d87b11ceb54461753f8434311d9a80";
pub const PINNED_DEFAULT_INTERFACE_TOKEN_BYTES_516_1687: [u8; 16] = [
    0xc2, 0xd8, 0x7b, 0x11, 0xce, 0xb5, 0x44, 0x61, 0x75, 0x3f, 0x84, 0x34, 0x31, 0x1d, 0x9a, 0x80,
];

/// Construct the exact `0x0072` payload for the pinned built-in `default`
/// interface profile.
///
/// Static provenance shows that this remainder is resolved through the
/// serialized `world.hub` string-table handle, not computed while sending the
/// packet. The retained DMBs contain the missing-handle sentinel and do not
/// prove a general token generator, so this constructor deliberately pins the
/// corpus value and accepts only independently established runtime inputs.
pub fn encode_pinned_default_server_information_516_1687(
    world_name: &str,
    status: &str,
    instance_word: u32,
) -> Result<Vec<u8>, DecodeError> {
    if instance_word > 0x7fff_ffff
        || world_name.as_bytes().contains(&0)
        || status.as_bytes().contains(&0)
    {
        return Err(DecodeError::InvalidInitializationPacket);
    }

    let remainder = ServerInformationRemainder5161687 {
        format: 1,
        world_hub: "",
        reserved_zero: 0,
        interface_name: "default",
        marker: [4, 2],
        reserved_zeros: [0; 6],
        opaque_word: 1,
        token: PINNED_DEFAULT_INTERFACE_TOKEN_516_1687,
        token_bytes: PINNED_DEFAULT_INTERFACE_TOKEN_BYTES_516_1687,
        suffix: [4, 2, 0, 0],
    };
    encode_configured_server_information_516_1687(world_name, status, instance_word, &remainder)
}

/// Construct `0x0072` with an explicitly configured remainder, including the
/// caller-supplied `world.hub` string and independently selected interface.
pub fn encode_configured_server_information_516_1687(
    world_name: &str,
    status: &str,
    instance_word: u32,
    configured_remainder: &ServerInformationRemainder5161687<'_>,
) -> Result<Vec<u8>, DecodeError> {
    if instance_word > 0x7fff_ffff
        || world_name.as_bytes().contains(&0)
        || status.as_bytes().contains(&0)
    {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    let remainder = encode_server_information_remainder_516_1687(configured_remainder)?;
    let tail = ServerInformationTail5161687 {
        marker: *b"SR",
        status,
        reserved_zeros: [0; 9],
        instance_word,
        opaque_remainder: &remainder,
    };
    let tail = encode_server_information_tail_516_1687(&tail)?;
    encode_server_information_payload(world_name, &tail)
}

/// Diagnostic mismatch against the capture-proven built-in-interface profile.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DefaultInterfaceIdentityError {
    InterfaceName,
    OpaqueWord,
    Token,
}

impl fmt::Display for DefaultInterfaceIdentityError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InterfaceName => f.write_str("interface name is not `default`"),
            Self::OpaqueWord => f.write_str("default-interface opaque word is not 1"),
            Self::Token => f.write_str("default-interface token differs from the pinned corpus"),
        }
    }
}

impl std::error::Error for DefaultInterfaceIdentityError {}

impl ServerInformationRemainder5161687<'_> {
    /// Validate the exact identity fields observed for BYOND's built-in
    /// interface. Custom DMF interfaces must not use this validator.
    pub fn validate_pinned_default_interface(&self) -> Result<(), DefaultInterfaceIdentityError> {
        if self.interface_name != "default" {
            return Err(DefaultInterfaceIdentityError::InterfaceName);
        }
        if self.opaque_word != 1 {
            return Err(DefaultInterfaceIdentityError::OpaqueWord);
        }
        if self.token != PINNED_DEFAULT_INTERFACE_TOKEN_516_1687
            || self.token_bytes != PINNED_DEFAULT_INTERFACE_TOKEN_BYTES_516_1687
        {
            return Err(DefaultInterfaceIdentityError::Token);
        }
        Ok(())
    }

    /// Classify the independently encoded interface identity fields.
    pub fn interface_profile(&self) -> ServerInterfaceProfile5161687 {
        if self.validate_pinned_default_interface().is_ok() {
            ServerInterfaceProfile5161687::PinnedDefaultInterface
        } else {
            ServerInterfaceProfile5161687::CustomOrUnknownInterface
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServerInterfaceProfile5161687 {
    PinnedDefaultInterface,
    CustomOrUnknownInterface,
}

fn decode_lower_hex_token_516_1687(token: &str) -> Result<[u8; 16], DecodeError> {
    if token.len() != 32 {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    let mut decoded = [0; 16];
    for (index, pair) in token.as_bytes().chunks_exact(2).enumerate() {
        let nibble = |byte| match byte {
            b'0'..=b'9' => Some(byte - b'0'),
            b'a'..=b'f' => Some(byte - b'a' + 10),
            _ => None,
        };
        decoded[index] = (nibble(pair[0]).ok_or(DecodeError::InvalidInitializationPacket)? << 4)
            | nibble(pair[1]).ok_or(DecodeError::InvalidInitializationPacket)?;
    }
    Ok(decoded)
}

pub fn decode_server_information_remainder_516_1687(
    remainder: &[u8],
) -> Result<ServerInformationRemainder5161687<'_>, DecodeError> {
    if remainder.len() < 3 + 1 + 2 + 6 + 4 + 1 + 4 {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    let hub_end = remainder[1..]
        .iter()
        .position(|&byte| byte == 0)
        .map(|offset| offset + 1)
        .ok_or(DecodeError::InvalidInitializationPacket)?;
    let interface_start = hub_end + 2;
    if interface_start >= remainder.len() || remainder[hub_end + 1] != 0 {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    let interface_end = remainder[interface_start..]
        .iter()
        .position(|&byte| byte == 0)
        .map(|offset| offset + interface_start)
        .ok_or(DecodeError::InvalidInitializationPacket)?;
    let marker_start = interface_end + 1;
    let token_start = marker_start + 12;
    if token_start >= remainder.len() - 4 {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    let token_end = remainder[token_start..remainder.len() - 4]
        .iter()
        .position(|&byte| byte == 0)
        .map(|offset| offset + token_start)
        .ok_or(DecodeError::InvalidInitializationPacket)?;
    if token_end + 5 != remainder.len() {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    let reserved_zeros: [u8; 6] = remainder[marker_start + 2..marker_start + 8]
        .try_into()
        .expect("length checked");
    if reserved_zeros != [0; 6] {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    let marker: [u8; 2] = remainder[marker_start..marker_start + 2]
        .try_into()
        .expect("length checked");
    let suffix: [u8; 4] = remainder[token_end + 1..]
        .try_into()
        .expect("length checked");
    if remainder[0] != 1 || marker != [4, 2] || suffix != [4, 2, 0, 0] {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    let token = std::str::from_utf8(&remainder[token_start..token_end])
        .map_err(|_| DecodeError::InvalidInitializationPacket)?;
    let token_bytes = decode_lower_hex_token_516_1687(token)?;
    Ok(ServerInformationRemainder5161687 {
        format: remainder[0],
        world_hub: std::str::from_utf8(&remainder[1..hub_end])
            .map_err(|_| DecodeError::InvalidInitializationPacket)?,
        reserved_zero: remainder[hub_end + 1],
        interface_name: std::str::from_utf8(&remainder[interface_start..interface_end])
            .map_err(|_| DecodeError::InvalidInitializationPacket)?,
        marker,
        reserved_zeros,
        opaque_word: u32::from_le_bytes(
            remainder[marker_start + 8..marker_start + 12]
                .try_into()
                .expect("length checked"),
        ),
        token,
        token_bytes,
        suffix,
    })
}

pub fn encode_server_information_remainder_516_1687(
    value: &ServerInformationRemainder5161687<'_>,
) -> Result<Vec<u8>, DecodeError> {
    if value.format != 1
        || value.reserved_zero != 0
        || value.marker != [4, 2]
        || value.reserved_zeros != [0; 6]
        || value.suffix != [4, 2, 0, 0]
        || value.world_hub.as_bytes().contains(&0)
        || value.interface_name.as_bytes().contains(&0)
        || decode_lower_hex_token_516_1687(value.token)? != value.token_bytes
    {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    let mut out = Vec::with_capacity(60);
    out.push(value.format);
    out.extend_from_slice(value.world_hub.as_bytes());
    out.push(0);
    out.push(value.reserved_zero);
    out.extend_from_slice(value.interface_name.as_bytes());
    out.push(0);
    out.extend_from_slice(&value.marker);
    out.extend_from_slice(&value.reserved_zeros);
    out.extend_from_slice(&value.opaque_word.to_le_bytes());
    out.extend_from_slice(value.token.as_bytes());
    out.push(0);
    out.extend_from_slice(&value.suffix);
    Ok(out)
}

pub fn encode_server_information_tail_516_1687(
    value: &ServerInformationTail5161687<'_>,
) -> Result<Vec<u8>, DecodeError> {
    if value.marker != *b"SR"
        || value.reserved_zeros != [0; 9]
        || value.status.as_bytes().contains(&0)
    {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    let mut out = Vec::with_capacity(16 + value.status.len() + value.opaque_remainder.len());
    out.extend_from_slice(&value.marker);
    out.push(0);
    out.extend_from_slice(value.status.as_bytes());
    out.extend_from_slice(&value.reserved_zeros);
    out.extend_from_slice(&value.instance_word.to_le_bytes());
    out.extend_from_slice(value.opaque_remainder);
    Ok(out)
}

pub fn decode_server_information_tail_516_1687(
    tail: &[u8],
) -> Result<ServerInformationTail5161687<'_>, DecodeError> {
    if tail.len() < 16 || tail[..3] != *b"SR\0" {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    let marker: [u8; 2] = tail[..2].try_into().expect("length checked");
    let (status_end, reserved_start) = if tail[3] == 0 {
        (3, 3)
    } else {
        let end = tail[3..]
            .iter()
            .position(|byte| *byte == 0)
            .map(|offset| offset + 3)
            .ok_or(DecodeError::InvalidInitializationPacket)?;
        // The status terminator is also the first byte of the invariant
        // nine-zero region; a non-empty status therefore lengthens the tail
        // by exactly its byte length.
        (end, end)
    };
    let instance_start = reserved_start + 9;
    if tail.len() < instance_start + 4 {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    let reserved_zeros: [u8; 9] = tail[reserved_start..instance_start]
        .try_into()
        .expect("length checked");
    if reserved_zeros != [0; 9] {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    Ok(ServerInformationTail5161687 {
        marker,
        status: std::str::from_utf8(&tail[3..status_end])
            .map_err(|_| DecodeError::InvalidInitializationPacket)?,
        reserved_zeros,
        instance_word: u32::from_le_bytes(
            tail[instance_start..instance_start + 4]
                .try_into()
                .expect("length checked"),
        ),
        opaque_remainder: &tail[instance_start + 4..],
    })
}

pub fn decode_server_information(payload: &[u8]) -> Result<ServerInformation<'_>, DecodeError> {
    let name_end = payload
        .iter()
        .position(|&byte| byte == 0)
        .ok_or(DecodeError::InvalidInitializationPacket)?;
    let world_name = std::str::from_utf8(&payload[..name_end])
        .map_err(|_| DecodeError::InvalidInitializationPacket)?;
    Ok(ServerInformation {
        world_name,
        opaque_tail: &payload[name_end + 1..],
    })
}

/// Validate both nested target-specific `0x0072` boundaries. The ordinary
/// decoder remains available for forward-compatible versions.
pub fn decode_server_information_516_1687(
    payload: &[u8],
) -> Result<ServerInformation5161687<'_>, DecodeError> {
    let information = decode_server_information(payload)?;
    let tail = decode_server_information_tail_516_1687(information.opaque_tail)?;
    let remainder = decode_server_information_remainder_516_1687(tail.opaque_remainder)?;
    Ok(ServerInformation5161687 {
        world_name: information.world_name,
        tail,
        remainder,
    })
}

pub fn encode_server_information_516_1687(
    value: &ServerInformation5161687<'_>,
) -> Result<Vec<u8>, DecodeError> {
    let remainder = encode_server_information_remainder_516_1687(&value.remainder)?;
    if value.tail.opaque_remainder != remainder {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    let tail = encode_server_information_tail_516_1687(&value.tail)?;
    encode_server_information_payload(value.world_name, &tail)
}

pub fn encode_server_information_payload(
    world_name: &str,
    opaque_tail: &[u8],
) -> Result<Vec<u8>, DecodeError> {
    if world_name.as_bytes().contains(&0) {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    let mut payload = Vec::with_capacity(world_name.len() + 1 + opaque_tail.len());
    payload.extend_from_slice(world_name.as_bytes());
    payload.push(0);
    payload.extend_from_slice(opaque_tail);
    Ok(payload)
}

/// Encode an ordinary server-to-client 516.1687 frame. The type and length are
/// plaintext; RUNSUB state is reset for every payload, as confirmed by the
/// official login corpus.
pub fn encode_encrypted_server_frame(
    packet_type: u16,
    payload: &[u8],
    key: u32,
) -> Result<Vec<u8>, DecodeError> {
    let mut runsub = RunsubState::new(key, 0);
    let encoded = runsub.encrypt_message(payload);
    let declared =
        u16::try_from(encoded.len()).map_err(|_| DecodeError::InvalidEncryptedInteractiveFrame)?;
    let mut frame = Vec::with_capacity(4 + encoded.len());
    frame.extend_from_slice(&packet_type.to_be_bytes());
    frame.extend_from_slice(&declared.to_be_bytes());
    frame.extend_from_slice(&encoded);
    Ok(frame)
}

/// Encode a post-handshake client-to-server frame. This also covers the
/// initialization `0x001a` frame: its on-wire envelope is the same sequenced
/// type/length form, although it is decoded separately because its payload
/// contract is unique.
pub fn encode_encrypted_client_frame(
    sequence: u16,
    packet_type: u16,
    payload: &[u8],
    key: u32,
) -> Result<Vec<u8>, DecodeError> {
    let mut runsub = RunsubState::new(key, 0);
    let encoded = runsub.encrypt_message(payload);
    let declared =
        u16::try_from(encoded.len()).map_err(|_| DecodeError::InvalidEncryptedInteractiveFrame)?;
    let mut frame = Vec::with_capacity(6 + encoded.len());
    frame.extend_from_slice(&sequence.to_be_bytes());
    frame.extend_from_slice(&packet_type.to_be_bytes());
    frame.extend_from_slice(&declared.to_be_bytes());
    frame.extend_from_slice(&encoded);
    Ok(frame)
}

pub fn decode_client_phase_one<'a>(
    input: &'a [u8],
    key: u32,
    maximum: usize,
    sequences: &mut ClientSequenceState,
) -> Result<(ClientPhaseOne, &'a [u8]), DecodeError> {
    let (sequence, payload, tail) = decode_encrypted_client_phase_one(input, key, maximum)?;
    sequences.validate_and_advance(sequence)?;
    if payload.len() != 50 {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    Ok((
        ClientPhaseOne {
            sequence,
            opaque_payload: payload,
        },
        tail,
    ))
}

pub fn decode_client_phase_two_ack<'a>(
    input: &'a [u8],
    key: u32,
    maximum: usize,
    sequences: &mut ClientSequenceState,
) -> Result<(ClientPhaseTwoAck, &'a [u8]), DecodeError> {
    let (sequence, kind, payload, tail) = decode_encrypted_client_frame(input, key, maximum)?;
    sequences.validate_and_advance(sequence)?;
    if kind != CLIENT_PHASE_TWO_ACK_TYPE {
        return Err(DecodeError::InvalidInitializationPacket);
    }
    let acknowledgement = decode_client_acknowledgement(&payload)?;
    Ok((
        ClientPhaseTwoAck {
            sequence,
            opaque_payload: acknowledgement.ignored_extension.to_vec(),
        },
        tail,
    ))
}

/// Decode one post-handshake server-to-client frame from the pinned 516.1687
/// format. Type and length are plaintext; the declared payload includes the
/// trailing RUNSUB checksum. Checksum state resets to zero for each frame.
pub fn decode_encrypted_server_frame(
    input: &[u8],
    key: u32,
    maximum: usize,
) -> Result<(u16, Vec<u8>, &[u8]), DecodeError> {
    if input.len() < 4 {
        return Err(DecodeError::Incomplete {
            needed: 4 - input.len(),
        });
    }
    let packet_type = u16::from_be_bytes([input[0], input[1]]);
    let declared = u16::from_be_bytes([input[2], input[3]]) as usize;
    if declared > maximum {
        return Err(DecodeError::FrameTooLarge { declared, maximum });
    }
    let total = 4 + declared;
    if input.len() < total {
        return Err(DecodeError::Incomplete {
            needed: total - input.len(),
        });
    }
    let mut runsub = RunsubState::new(key, 0);
    let plaintext = runsub.decrypt_message(&input[4..total])?;
    Ok((packet_type, plaintext, &input[total..]))
}

/// Decode the first client phase packet (`0x001a`) observed in the official
/// 516.1687 login. Its declared payload includes the trailing checksum.
pub fn decode_encrypted_client_phase_one(
    input: &[u8],
    key: u32,
    maximum: usize,
) -> Result<(u16, Vec<u8>, &[u8]), DecodeError> {
    if input.len() < 6 {
        return Err(DecodeError::Incomplete {
            needed: 6 - input.len(),
        });
    }
    if u16::from_be_bytes([input[2], input[3]]) != 0x001a {
        return Err(DecodeError::InvalidEncryptedInteractiveFrame);
    }
    let declared = u16::from_be_bytes([input[4], input[5]]) as usize;
    if declared > maximum {
        return Err(DecodeError::FrameTooLarge { declared, maximum });
    }
    let total = 6usize
        .checked_add(declared)
        .ok_or(DecodeError::InvalidEncryptedInteractiveFrame)?;
    if input.len() < total {
        return Err(DecodeError::Incomplete {
            needed: total - input.len(),
        });
    }
    let mut runsub = RunsubState::new(key, 0);
    let plaintext = runsub.decrypt_message(&input[6..total])?;
    Ok((
        u16::from_be_bytes([input[0], input[1]]),
        plaintext,
        &input[total..],
    ))
}

/// Decode an ordinary post-handshake client-to-server frame from the pinned
/// 516.1687 format. Sequence, type, and length are plaintext; unlike the
/// special `0x001a`, the declared payload includes its checksum.
pub type DecodedClientFrame<'a> = (u16, u16, Vec<u8>, &'a [u8]);

pub fn decode_encrypted_client_frame(
    input: &[u8],
    key: u32,
    maximum: usize,
) -> Result<DecodedClientFrame<'_>, DecodeError> {
    if input.len() < 6 {
        return Err(DecodeError::Incomplete {
            needed: 6 - input.len(),
        });
    }
    let sequence = u16::from_be_bytes([input[0], input[1]]);
    let packet_type = u16::from_be_bytes([input[2], input[3]]);
    let declared = u16::from_be_bytes([input[4], input[5]]) as usize;
    if declared > maximum {
        return Err(DecodeError::FrameTooLarge { declared, maximum });
    }
    let total = 6 + declared;
    if input.len() < total {
        return Err(DecodeError::Incomplete {
            needed: total - input.len(),
        });
    }
    let mut runsub = RunsubState::new(key, 0);
    let plaintext = runsub.decrypt_message(&input[6..total])?;
    Ok((sequence, packet_type, plaintext, &input[total..]))
}

/// Experimental representation of the modern Dream Seeker client handshake.
///
/// This is based on incomplete public reverse-engineering documentation. It is
/// deliberately decode-only: parsing this does not establish a session, derive
/// an encryption key, or imply that we know how to construct the server reply.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InteractiveClientHandshake<'a> {
    pub byond_version: u32,
    pub minimum_version: u32,
    pub encryption_key_modified: u32,
    pub first_sequence: u16,
    pub byond_minor_version: u32,
    /// Version-dependent bytes following the documented 18-byte prefix.
    pub extension: &'a [u8],
}

pub const DEFAULT_MAX_CLIENT_HANDSHAKE_EXTENSION_LEN: usize = 4096;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClientHandshakeExtension<'a> {
    None,
    Partial(&'a [u8]),
    CapabilityWord { raw: u32, trailing: &'a [u8] },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClientHandshakeCapabilities(u32);

impl ClientHandshakeCapabilities {
    pub const PINNED_516_1687: u32 = 0xc0a0_0000;

    pub const fn raw(self) -> u32 {
        self.0
    }

    pub const fn matches_pinned_516_1687(self) -> bool {
        self.0 == Self::PINNED_516_1687
    }

    /// Every client capability bit is still semantically unknown. This view
    /// makes that explicit while retaining the exact word.
    pub const fn retained_unknown_bits(self) -> u32 {
        self.0
    }

    /// Bit-level difference from the sole retained target capability word.
    /// This is useful for diagnostics and does not assign meanings to bits.
    pub const fn difference_from_pinned_516_1687(self) -> u32 {
        self.0 ^ Self::PINNED_516_1687
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PinnedClientCompatibilityError {
    WrongVersion(u32),
    WrongMinorVersion(u32),
    MinimumVersionAboveTarget(u32),
    MissingPinnedExtension(usize),
    CapabilityWordMismatch(u32),
    UnexpectedTrailingExtension(usize),
}

impl<'a> InteractiveClientHandshake<'a> {
    /// Validate only target-version facts; extension bytes remain permitted
    /// because the framing explicitly makes them version-dependent.
    pub const fn validate_516_1687(self) -> Result<Self, PinnedClientCompatibilityError> {
        if self.byond_version != 516 {
            return Err(PinnedClientCompatibilityError::WrongVersion(
                self.byond_version,
            ));
        }
        if self.byond_minor_version != 1687 {
            return Err(PinnedClientCompatibilityError::WrongMinorVersion(
                self.byond_minor_version,
            ));
        }
        if self.minimum_version > 516 {
            return Err(PinnedClientCompatibilityError::MinimumVersionAboveTarget(
                self.minimum_version,
            ));
        }
        if self.extension.len() < 4 {
            return Err(PinnedClientCompatibilityError::MissingPinnedExtension(
                self.extension.len(),
            ));
        }
        Ok(self)
    }

    /// Validate identity with the exact retained desktop 516.1687 handshake.
    /// Normal compatibility policy should use [`Self::validate_516_1687`],
    /// which intentionally accepts future capability words and trailing data.
    pub fn validate_exact_pinned_516_1687(self) -> Result<Self, PinnedClientCompatibilityError> {
        self.validate_516_1687()?;
        let ClientHandshakeExtension::CapabilityWord { raw, trailing } = self.extension_kind()
        else {
            unreachable!("baseline validation requires four extension bytes")
        };
        if raw != ClientHandshakeCapabilities::PINNED_516_1687 {
            return Err(PinnedClientCompatibilityError::CapabilityWordMismatch(raw));
        }
        if !trailing.is_empty() {
            return Err(PinnedClientCompatibilityError::UnexpectedTrailingExtension(
                trailing.len(),
            ));
        }
        Ok(self)
    }

    pub fn extension_kind(self) -> ClientHandshakeExtension<'a> {
        match self.extension {
            [] => ClientHandshakeExtension::None,
            bytes if bytes.len() < 4 => ClientHandshakeExtension::Partial(bytes),
            bytes => ClientHandshakeExtension::CapabilityWord {
                raw: u32::from_le_bytes(bytes[..4].try_into().expect("length checked")),
                trailing: &bytes[4..],
            },
        }
    }

    pub fn capabilities(self) -> Option<ClientHandshakeCapabilities> {
        match self.extension_kind() {
            ClientHandshakeExtension::CapabilityWord { raw, .. } => {
                Some(ClientHandshakeCapabilities(raw))
            }
            ClientHandshakeExtension::None | ClientHandshakeExtension::Partial(_) => None,
        }
    }
}

/// Parse a complete modern CtoS `0x0001` frame.
///
/// Interactive framing is distinct from the legacy `0x83` Topic envelope:
/// `type:u16be | length:u16be | payload`, with all handshake fields little
/// endian. Older clients may omit the final minor-version field and are not
/// accepted by this intentionally strict parser.
pub fn decode_interactive_client_handshake(
    input: &[u8],
) -> Result<(InteractiveClientHandshake<'_>, &[u8]), DecodeError> {
    decode_interactive_client_handshake_with_limit(
        input,
        DEFAULT_MAX_CLIENT_HANDSHAKE_EXTENSION_LEN,
    )
}

pub fn decode_interactive_client_handshake_with_limit(
    input: &[u8],
    maximum_extension_len: usize,
) -> Result<(InteractiveClientHandshake<'_>, &[u8]), DecodeError> {
    if input.len() < 4 {
        return Err(DecodeError::Incomplete {
            needed: 4 - input.len(),
        });
    }
    let packet_type = u16::from_be_bytes([input[0], input[1]]);
    let payload_len = u16::from_be_bytes([input[2], input[3]]) as usize;
    if packet_type != INTERACTIVE_HANDSHAKE_TYPE || payload_len < MODERN_CLIENT_HANDSHAKE_LEN {
        return Err(DecodeError::InvalidInteractiveHandshake);
    }
    let frame_len = 4usize
        .checked_add(payload_len)
        .ok_or(DecodeError::InvalidInteractiveHandshake)?;
    if input.len() < frame_len {
        return Err(DecodeError::Incomplete {
            needed: frame_len - input.len(),
        });
    }
    let payload = &input[4..frame_len];
    let extension_len = payload_len - MODERN_CLIENT_HANDSHAKE_LEN;
    if extension_len > maximum_extension_len {
        return Err(DecodeError::FrameTooLarge {
            declared: extension_len,
            maximum: maximum_extension_len,
        });
    }
    let read_u32 = |offset| u32::from_le_bytes(payload[offset..offset + 4].try_into().unwrap());
    Ok((
        InteractiveClientHandshake {
            byond_version: read_u32(0),
            minimum_version: read_u32(4),
            encryption_key_modified: read_u32(8),
            first_sequence: u16::from_le_bytes(payload[12..14].try_into().unwrap()),
            byond_minor_version: read_u32(14),
            extension: &payload[MODERN_CLIENT_HANDSHAKE_LEN..],
        },
        &input[frame_len..],
    ))
}

pub fn encode_interactive_client_handshake(
    value: InteractiveClientHandshake<'_>,
) -> Result<Vec<u8>, DecodeError> {
    encode_interactive_client_handshake_with_limit(
        value,
        DEFAULT_MAX_CLIENT_HANDSHAKE_EXTENSION_LEN,
    )
}

pub fn encode_interactive_client_handshake_with_limit(
    value: InteractiveClientHandshake<'_>,
    maximum_extension_len: usize,
) -> Result<Vec<u8>, DecodeError> {
    if value.extension.len() > maximum_extension_len {
        return Err(DecodeError::FrameTooLarge {
            declared: value.extension.len(),
            maximum: maximum_extension_len,
        });
    }
    let payload_len = MODERN_CLIENT_HANDSHAKE_LEN
        .checked_add(value.extension.len())
        .ok_or(DecodeError::InvalidInteractiveHandshake)?;
    let payload_len =
        u16::try_from(payload_len).map_err(|_| DecodeError::InvalidInteractiveHandshake)?;
    let mut output = Vec::with_capacity(4 + usize::from(payload_len));
    output.extend_from_slice(&INTERACTIVE_HANDSHAKE_TYPE.to_be_bytes());
    output.extend_from_slice(&payload_len.to_be_bytes());
    output.extend_from_slice(&value.byond_version.to_le_bytes());
    output.extend_from_slice(&value.minimum_version.to_le_bytes());
    output.extend_from_slice(&value.encryption_key_modified.to_le_bytes());
    output.extend_from_slice(&value.first_sequence.to_le_bytes());
    output.extend_from_slice(&value.byond_minor_version.to_le_bytes());
    output.extend_from_slice(value.extension);
    Ok(output)
}

/// Advance the interactive CtoS sequence state documented by
/// `byond-data-docs`, using explicitly wrapping 32-bit arithmetic.
pub fn advance_interactive_sequence(current: u16) -> u16 {
    let multiplied = u32::from(current).wrapping_mul(0x43d4);
    let mixed = multiplied.wrapping_add((multiplied / 0xfff1).wrapping_mul(15));
    let next = mixed as u16;
    if next == 0 { 1 } else { next }
}

impl std::error::Error for DecodeError {}

/// A borrowed BYOND frame. `payload` contains exactly the bytes covered by the
/// big-endian length field; the four-byte header is excluded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Frame<'a> {
    pub packet_id: u8,
    pub payload: &'a [u8],
}

/// Decode one frame and return it plus the unused tail of `input`.
///
/// The observed common envelope is `00 | packet-id | len:u16be | payload`.
/// It is a useful discriminator/framing primitive, not a claim that all
/// interactive packet types have been understood.
pub fn decode_frame(input: &[u8], maximum: usize) -> Result<(Frame<'_>, &[u8]), DecodeError> {
    if input.len() < 4 {
        return Err(DecodeError::Incomplete {
            needed: 4 - input.len(),
        });
    }
    if input[0] != 0 {
        return Err(DecodeError::InvalidPrefix(input[0]));
    }
    let declared = u16::from_be_bytes([input[2], input[3]]) as usize;
    if declared > maximum {
        return Err(DecodeError::FrameTooLarge { declared, maximum });
    }
    let total = 4usize
        .checked_add(declared)
        .ok_or(DecodeError::FrameTooLarge { declared, maximum })?;
    if input.len() < total {
        return Err(DecodeError::Incomplete {
            needed: total - input.len(),
        });
    }
    Ok((
        Frame {
            packet_id: input[1],
            payload: &input[4..total],
        },
        &input[total..],
    ))
}

/// Encode the legacy stateless request that invokes `world.Topic()`.
/// A leading `?` is added when absent, matching established query clients.
pub fn encode_topic_request(topic: &str) -> Result<Vec<u8>, DecodeError> {
    let add_question = !topic.starts_with('?');
    let topic_len = topic.len() + usize::from(add_question);
    let payload_len = TOPIC_REQUEST_RESERVED + topic_len + 1;
    let payload_len_u16 = u16::try_from(payload_len).map_err(|_| DecodeError::FrameTooLarge {
        declared: payload_len,
        maximum: u16::MAX as usize,
    })?;
    let mut out = Vec::with_capacity(4 + payload_len);
    out.extend_from_slice(&[0, TOPIC_PACKET_ID]);
    out.extend_from_slice(&payload_len_u16.to_be_bytes());
    out.extend_from_slice(&[0; TOPIC_REQUEST_RESERVED]);
    if add_question {
        out.push(b'?');
    }
    out.extend_from_slice(topic.as_bytes());
    out.push(0);
    Ok(out)
}

/// Decode the well-known request form. The returned topic includes its `?`.
pub fn decode_topic_request(frame: Frame<'_>) -> Result<&str, DecodeError> {
    if frame.packet_id != TOPIC_PACKET_ID {
        return Err(DecodeError::UnexpectedPacketId(frame.packet_id));
    }
    if frame.payload.len() < TOPIC_REQUEST_RESERVED + 2
        || frame.payload[..TOPIC_REQUEST_RESERVED] != [0; TOPIC_REQUEST_RESERVED]
        || frame.payload.last() != Some(&0)
    {
        return Err(DecodeError::InvalidTopicRequest);
    }
    let bytes = &frame.payload[TOPIC_REQUEST_RESERVED..frame.payload.len() - 1];
    if !bytes.starts_with(b"?") {
        return Err(DecodeError::InvalidTopicRequest);
    }
    std::str::from_utf8(bytes).map_err(|_| DecodeError::InvalidTopicRequest)
}

/// Values observed in replies to stateless Topic queries.
#[derive(Debug, Clone, PartialEq)]
pub enum TopicResponse<'a> {
    Text(&'a str),
    Number(f32),
    Unknown { type_tag: u8, bytes: &'a [u8] },
}

/// Encode a textual result for a stateless Topic request.
pub fn encode_topic_text_response(text: &str) -> Result<Vec<u8>, DecodeError> {
    encode_topic_response_payload(0x06, text.as_bytes(), true)
}

/// Encode a numeric result for a stateless Topic request.
pub fn encode_topic_number_response(number: f32) -> Result<Vec<u8>, DecodeError> {
    encode_topic_response_payload(0x2a, &number.to_le_bytes(), false)
}

fn encode_topic_response_payload(tag: u8, value: &[u8], nul: bool) -> Result<Vec<u8>, DecodeError> {
    let payload_len = 1usize + value.len() + usize::from(nul);
    let payload_len_u16 = u16::try_from(payload_len).map_err(|_| DecodeError::FrameTooLarge {
        declared: payload_len,
        maximum: u16::MAX as usize,
    })?;
    let mut out = Vec::with_capacity(4 + payload_len);
    out.extend_from_slice(&[0, TOPIC_PACKET_ID]);
    out.extend_from_slice(&payload_len_u16.to_be_bytes());
    out.push(tag);
    out.extend_from_slice(value);
    if nul {
        out.push(0);
    }
    Ok(out)
}

/// Decode known `0x83` response values. Type 0x06 is NUL-terminated text and
/// type 0x2a is a four-byte little-endian BYOND number.
pub fn decode_topic_response(frame: Frame<'_>) -> Result<TopicResponse<'_>, DecodeError> {
    if frame.packet_id != TOPIC_PACKET_ID {
        return Err(DecodeError::UnexpectedPacketId(frame.packet_id));
    }
    let (&tag, value) = frame
        .payload
        .split_first()
        .ok_or(DecodeError::InvalidResponse)?;
    match tag {
        0x06 => {
            let text = value.strip_suffix(&[0]).unwrap_or(value);
            Ok(TopicResponse::Text(
                std::str::from_utf8(text).map_err(|_| DecodeError::InvalidResponse)?,
            ))
        }
        0x2a if value.len() == 4 => Ok(TopicResponse::Number(f32::from_le_bytes(
            value.try_into().unwrap(),
        ))),
        _ => Ok(TopicResponse::Unknown {
            type_tag: tag,
            bytes: value,
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// DreamDaemon's runs and region header (`captures/headless-net-bigmap-516.1687`): a 27x27 area of one instance, a turf
    /// row starting with two floors, and a run of two that ends the stream.
    #[test]
    fn tile_runs_match_dreamdaemon() {
        let ops = |cells: &[u32]| {
            tile_run_operations(cells)
                .iter()
                .map(|op| match op {
                    TileAppearanceOperation::Appearance(id) => id.to_string(),
                    TileAppearanceOperation::RepeatPrevious { additional_minus_one } => format!("r{additional_minus_one}"),
                })
                .collect::<Vec<_>>()
                .join(" ")
        };
        assert_eq!(ops(&[0; 729]), "0 r254 0 r254 0 r215");
        assert_eq!(ops(&[0, 0, 2, 0, 0, 0]), "0 0 2 0 r1");
        assert_eq!(ops(&[2, 0, 0]), "2 0 r0");
        // The 0x0061 of an eye landing at (3,97,2) on a 100x100 map with view 7: origin (0,73,1), 729 floors.
        assert_eq!(
            hex::encode(encode_tile_region([0, 73, 1], &[0; 729])),
            "00004900010000000000fffffffffe00000000fffffffffe00000000ffffffffd7"
        );
        let decoded = decode_tile_appearance_operations(&encode_tile_region([37, 37, 0], &[5, 5, 2])).unwrap();
        assert_eq!((decoded.origin, decoded.first_appearance), ([37, 37, 0], 5));
    }

    fn hex_bytes(value: &str) -> Vec<u8> {
        value
            .as_bytes()
            .chunks_exact(2)
            .map(|pair| {
                let digit = |byte: u8| match byte {
                    b'0'..=b'9' => byte - b'0',
                    b'a'..=b'f' => byte - b'a' + 10,
                    _ => panic!("invalid test hex"),
                };
                digit(pair[0]) << 4 | digit(pair[1])
            })
            .collect()
    }

    #[test]
    fn topic_request_matches_published_layout() {
        let bytes = encode_topic_request("status").unwrap();
        assert_eq!(bytes, b"\x00\x83\x00\x0d\0\0\0\0\0?status\0");
        let (frame, tail) = decode_frame(&bytes, DEFAULT_MAX_FRAME_LEN).unwrap();
        assert!(tail.is_empty());
        assert_eq!(decode_topic_request(frame).unwrap(), "?status");
    }

    #[test]
    fn decoder_is_incremental_and_preserves_tail() {
        let bytes = b"\x00\x83\x00\x03\x06x\0tail";
        assert_eq!(
            decode_frame(&bytes[..5], 100),
            Err(DecodeError::Incomplete { needed: 2 })
        );
        let (frame, tail) = decode_frame(bytes, 100).unwrap();
        assert_eq!(
            decode_topic_response(frame).unwrap(),
            TopicResponse::Text("x")
        );
        assert_eq!(tail, b"tail");
    }

    #[test]
    fn rejects_oversize_before_waiting_for_payload() {
        assert_eq!(
            decode_frame(b"\0\x83\xff\xff", 1024),
            Err(DecodeError::FrameTooLarge {
                declared: 65535,
                maximum: 1024,
            })
        );
    }

    #[test]
    fn decodes_numeric_response() {
        let mut bytes = vec![0, 0x83, 0, 5, 0x2a];
        bytes.extend_from_slice(&12.5f32.to_le_bytes());
        let (frame, _) = decode_frame(&bytes, 100).unwrap();
        assert_eq!(
            decode_topic_response(frame).unwrap(),
            TopicResponse::Number(12.5)
        );
    }

    #[test]
    fn response_encoders_round_trip() {
        let text = encode_topic_text_response("ok").unwrap();
        let (frame, tail) = decode_frame(&text, 100).unwrap();
        assert!(tail.is_empty());
        assert_eq!(
            decode_topic_response(frame).unwrap(),
            TopicResponse::Text("ok")
        );

        let number = encode_topic_number_response(3.0).unwrap();
        let (frame, tail) = decode_frame(&number, 100).unwrap();
        assert!(tail.is_empty());
        assert_eq!(
            decode_topic_response(frame).unwrap(),
            TopicResponse::Number(3.0)
        );
    }

    #[test]
    fn decodes_pinned_516_1687_handshake_capture() {
        let bytes = [
            0x00, 0x01, 0x00, 0x16, // BE type and 22-byte payload length
            0x04, 0x02, 0x00, 0x00, // version 516
            0x14, 0x01, 0x00, 0x00, // minimum version 276
            0x3a, 0x76, 0x91, 0x4a, // modified key
            0x8a, 0xdb, // first sequence
            0x97, 0x06, 0x00, 0x00, // minor/build 1687
            0x00, 0x00, 0xa0, 0xc0, // unknown 516 extension
        ];
        let (handshake, tail) = decode_interactive_client_handshake(&bytes).unwrap();
        assert_eq!(
            handshake,
            InteractiveClientHandshake {
                byond_version: 516,
                minimum_version: 276,
                encryption_key_modified: 0x4a91_763a,
                first_sequence: 0xdb8a,
                byond_minor_version: 1687,
                extension: &[0, 0, 0xa0, 0xc0],
            }
        );
        assert!(tail.is_empty());
    }

    #[test]
    fn rejects_old_or_wrong_interactive_handshake_shapes() {
        assert_eq!(
            decode_interactive_client_handshake(&[0, 1, 0, 17]),
            Err(DecodeError::InvalidInteractiveHandshake)
        );
        assert_eq!(
            decode_interactive_client_handshake(&[0, 2, 0, 18]),
            Err(DecodeError::InvalidInteractiveHandshake)
        );
    }

    #[test]
    fn sequence_advancement_golden_values() {
        let mut sequence = 1;
        let expected = [17364, 46375, 2410, 44842, 50445, 42252];
        for expected in expected {
            sequence = advance_interactive_sequence(sequence);
            assert_eq!(sequence, expected);
        }
    }

    #[test]
    fn recovers_and_updates_interactive_key_with_wrapping_arithmetic() {
        assert_eq!(recover_interactive_key(0x4a91_763a, 276, 516), 0x4ba5_783e);
        assert_eq!(recover_interactive_key(u32::MAX, 0, 1), 0);
        assert_eq!(add_server_key_contribution(u32::MAX, 2), 1);
    }

    #[test]
    fn runsub_matches_public_algorithm_golden_vector() {
        let mut encryption = RunsubState::new(0x1234_5678, 0);
        assert_eq!(
            encryption.encrypt_message(&[1, 2, 3]),
            [0x79, 0x3f, 0xd5, 6]
        );

        let mut decryption = RunsubState::new(0x1234_5678, 0);
        assert_eq!(
            decryption.decrypt_message(&[0x79, 0x3f, 0xd5, 6]),
            Ok(vec![1, 2, 3])
        );
        assert_eq!(decryption.checksum, 6);
    }

    #[test]
    fn runsub_rejects_bad_checksum_without_advancing_state() {
        let mut state = RunsubState::new(0x1234_5678, 9);
        assert!(matches!(
            state.decrypt_message(&[0, 0]),
            Err(DecodeError::RunsubChecksumMismatch { actual: 0, .. })
        ));
        assert_eq!(state.checksum, 9);
        assert_eq!(
            state.decrypt_message(&[]),
            Err(DecodeError::RunsubMissingChecksum)
        );
    }

    #[test]
    fn server_handshake_padding_examples_match_public_notes() {
        assert!(terminates_server_handshake_padding_one(0x06be_b95e));
        assert!(!terminates_server_handshake_padding_one(0x1ed6_88b0));
        assert!(terminates_server_handshake_padding_two(0x69b7_216b));
    }

    #[test]
    fn decrypts_official_516_1687_server_handshake_capture() {
        let client_key = recover_interactive_key(0x2c8e_4a0e, 276, 516);
        assert_eq!(client_key, 0x2da2_4c12);
        let encoded = [
            0x16, 0xc7, 0x36, 0x36, 0x20, 0x93, 0xc2, 0xc2, 0xc3, 0x5b, 0xa8, 0xb7, 0xfa, 0x2c,
            0x22, 0x5d, 0x36, 0x71, 0xda, 0x07, 0x14, 0x5d, 0xd3, 0x4c, 0xb3, 0x68, 0x18, 0x56,
            0xa3, 0xd2, 0x24, 0x3c, 0xa6, 0x1d, 0xed, 0x4a, 0x14, 0xae, 0xa1, 0x6c, 0x61, 0x28,
            0xb3, 0xcf, 0x07, 0xe0, 0x30, 0x2e,
        ];
        let mut runsub = RunsubState::new(client_key, 0);
        let plaintext = runsub.decrypt_message(&encoded).unwrap();
        assert_eq!(
            plaintext,
            [
                0x04, 0x02, 0x00, 0x00, 0xea, 0x01, 0x00, 0x00, 0x01, 0x01, 0x01, 0xe9, 0x1c, 0x1d,
                0x56, 0xcd, 0xe7, 0x3f, 0x7b, 0x22, 0x16, 0xe3, 0x71, 0xb6, 0x95, 0xe6, 0x26, 0x98,
                0xe1, 0xe6, 0x06, 0x16, 0x41, 0x8e, 0x4e, 0x88, 0x36, 0xe7, 0x9c, 0x20, 0xf5, 0x34,
                0xd4, 0x68, 0xe7, 0xda, 0x52,
            ]
        );
        assert_eq!(runsub.checksum, 0x2e);

        let handshake = decode_interactive_server_handshake_plaintext(&plaintext).unwrap();
        assert_eq!(handshake.byond_version, 516);
        assert_eq!(handshake.minimum_version, 490);
        assert_eq!(handshake.is_permanent_port, 1);
        assert_eq!(handshake.dmb_flags_has_ex, 1);
        assert_eq!(handshake.unknown, 1);
        assert_eq!(handshake.first_padding.len(), 12);
        assert_eq!(handshake.key_contribution, 0x26e6_95b6);
        assert_eq!(handshake.second_padding.len(), 20);
        assert_eq!(
            add_server_key_contribution(client_key, handshake.key_contribution),
            0x5488_e1c8
        );

        let reencoded = encode_interactive_server_handshake(
            client_key,
            516,
            490,
            1,
            1,
            1,
            &[0x561d_1ce9, 0x7b3f_e7cd, 0x71e3_1622],
            0x26e6_95b6,
            &[
                0x06e6_e198,
                0x4e8e_4116,
                0x9ce7_3688,
                0xd434_f520,
                0x52da_e768,
            ],
        )
        .unwrap();
        assert_eq!(&reencoded[..4], &[0, 1, 0, 0x30]);
        assert_eq!(&reencoded[4..], &encoded);
        assert_eq!(
            encode_pinned_516_1687_server_handshake(client_key).unwrap(),
            reencoded
        );
    }

    #[test]
    fn decrypts_official_516_1687_post_handshake_frames_independently() {
        let key = 0x5488_e1c8;
        let server_bytes = [
            0x00, 0x3b, 0x00, 0x2a, 0xc8, 0xc8, 0xc9, 0xe5, 0xe5, 0xe6, 0x74, 0x74, 0x74, 0x74,
            0x74, 0x74, 0xb4, 0x55, 0x1c, 0x1c, 0x20, 0xac, 0x43, 0x65, 0x1c, 0x1c, 0x1c, 0x5f,
            0x2f, 0x7a, 0xf1, 0x89, 0x13, 0xa4, 0x97, 0x8d, 0x8c, 0xaa, 0xa7, 0x14, 0x14, 0x18,
            0x2f, 0x89, 0x89, 0xa8, 0x00, 0xef, 0x00, 0x08, 0xc7, 0xfe, 0xfe, 0xfe, 0x01, 0x01,
            0x01, 0xfc,
        ];
        let (kind, phase_two, tail) =
            decode_encrypted_server_frame(&server_bytes, key, 1024).unwrap();
        assert_eq!(kind, 0x003b);
        assert_eq!(
            phase_two,
            [
                0, 0, 1, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0x40, 0xa1, 0, 0, 4, 2, 0xea, 1, 0, 0, 0, b'C',
                b'o', b'm', b'm', b'a', b'n', b'd', b's', 0, 0xff, 0x97, 6, 0, 0, 4, 2, 0, 0,
            ]
        );
        let (kind, phase_three, tail) = decode_encrypted_server_frame(tail, key, 1024).unwrap();
        assert_eq!(kind, 0x00ef);
        assert_eq!(phase_three, [0xff, 0xff, 0xff, 0xff, 0, 0, 0]);
        assert!(tail.is_empty());
    }

    #[test]
    fn server_frame_encoder_reproduces_official_phase_two() {
        let key = 0x5488_e1c8;
        let plaintext = hex_bytes(
            "00000100000100000000000040a100000402ea01000000436f6d6d616e647300ff9706000004020000",
        );
        let encoded =
            encode_encrypted_server_frame(SERVER_PHASE_TWO_TYPE, &plaintext, key).unwrap();
        assert_eq!(
            encoded,
            hex_bytes(
                "003b002ac8c8c9e5e5e6747474747474b4551c1c20ac43651c1c1c5f2f7af18913a4978d8caaa71414182f8989a8"
            )
        );
        let (kind, decoded, tail) = decode_encrypted_server_frame(&encoded, key, 1024).unwrap();
        assert_eq!(kind, SERVER_PHASE_TWO_TYPE);
        assert_eq!(decoded, plaintext);
        assert!(tail.is_empty());
    }

    #[test]
    fn typed_phase_decoders_validate_sequence_and_shape() {
        let key = 0x5488_e1c8;
        let phase_one = hex_bytes(
            "83ce001a0033c8c8a6854d7995614e3eab28a84759b3ca5e0d4243df598a26bdfe80c76c7148695cbebfd5ece5a4082746a9cb4a4a4a4a4a87",
        );
        let mut sequences = ClientSequenceState::new(0x83ce);
        let (decoded, tail) =
            decode_client_phase_one(&phase_one, key, 1024, &mut sequences).unwrap();
        assert_eq!(decoded.opaque_payload.len(), 50);
        let phase_payload =
            decode_client_phase_one_payload_516_1687(&decoded.opaque_payload).unwrap();
        assert_eq!(phase_payload.world_scoped_word, 0x3f1e_b931);
        assert_eq!(phase_payload.opaque_prefix.len(), 23);
        assert_eq!(phase_payload.persistent_client_token.len(), 16);
        assert_eq!(phase_payload.identity_form, 0x16);
        assert_eq!(phase_payload.opaque_trailer.len(), 5);
        assert_eq!(sequences.expected(), 0x1c8a);
        assert!(tail.is_empty());

        let ack = hex_bytes("1c8a00b7000100");
        let (decoded, tail) = decode_client_phase_two_ack(&ack, key, 1024, &mut sequences).unwrap();
        assert_eq!(decoded.sequence, 0x1c8a);
        assert!(decoded.opaque_payload.is_empty());
        assert_eq!(
            decoded.payload_kind(),
            AcknowledgementPayloadKind::Canonical
        );
        assert_eq!(encode_client_phase_two_ack_payload(), []);
        assert_eq!(sequences.expected(), 0x31b8);
        assert!(tail.is_empty());

        let extension = encode_encrypted_client_frame(
            sequences.expected(),
            CLIENT_PHASE_TWO_ACK_TYPE,
            &[0xa5; 256],
            key,
        )
        .unwrap();
        let (decoded, tail) =
            decode_client_phase_two_ack(&extension, key, 1024, &mut sequences).unwrap();
        assert_eq!(decoded.opaque_payload, vec![0xa5; 256]);
        assert_eq!(
            decoded.payload_kind(),
            AcknowledgementPayloadKind::IgnoredExtension(&[0xa5; 256])
        );
        assert!(tail.is_empty());
    }

    #[test]
    fn typed_initialization_responses_follow_official_sequence() {
        let key = 0x5488_e1c8;
        let bytes = hex_bytes("31b8000b0005c8c8c8c8001a03000d0003477f7fbad80019000100");
        let mut sequences = ClientSequenceState::new(0x31b8);
        let (first, tail) =
            decode_client_initialization_response(&bytes, key, 1024, &mut sequences).unwrap();
        assert!(matches!(
            first,
            ClientInitializationResponse::ViewReady {
                opaque: [0, 0, 0, 0],
                ..
            }
        ));
        let (second, tail) =
            decode_client_initialization_response(tail, key, 1024, &mut sequences).unwrap();
        assert!(matches!(
            second,
            ClientInitializationResponse::InputState {
                opaque: [0x7f, 0],
                ..
            }
        ));
        let (third, tail) =
            decode_client_initialization_response(tail, key, 1024, &mut sequences).unwrap();
        assert!(matches!(
            &third,
            ClientInitializationResponse::InitializationAck { .. }
        ));
        assert_eq!(
            third.acknowledgement_payload_kind(),
            Some(AcknowledgementPayloadKind::Canonical)
        );
        assert_eq!(encode_client_initialization_ack_payload(), []);
        assert!(tail.is_empty());
    }

    #[test]
    fn decodes_cache_miss_resource_identity() {
        assert_eq!(
            decode_single_resource_cache_entry(&hex_bytes("e4a5769b00")),
            Ok(ResourceCacheAdvertisement {
                resource_id: 0x9b76_a5e4,
                resource_type: 0,
            })
        );
        assert_eq!(
            decode_resource_request(&hex_bytes("e4a5769bffffffff0001000000")),
            Ok(ResourceRequest {
                resource_id: 0x9b76_a5e4,
                sentinel: u32::MAX,
                reserved_prefix: 0,
                part_index: 1,
                reserved_suffix: [0; 2],
            })
        );
    }

    #[test]
    fn classifies_capture_backed_appearance_and_map_prefixes() {
        let appearance = hex_bytes(
            "05000000426967426164450000ffff00000070000020002000000000000246000000000001ffff00000100030000000000000080400000",
        );
        let decoded = decode_appearance_description(&appearance).unwrap();
        assert_eq!(decoded.appearance_id, 5);
        assert_eq!(decoded.name, "BigBadE");
        assert_eq!(decoded.description, "");
        assert_eq!(decoded.icon_resource_index, 0xffff);
        assert_eq!(decoded.icon_state, "");
        assert_eq!(decoded.core_data.len(), 37);
        let core = decode_appearance_core(decoded.core_data).unwrap();
        assert_eq!(core.icon_width, 32);
        assert_eq!(core.icon_height, 32);
        assert_eq!(core.direction, 2);
        assert_eq!(core.raw_flags, 0x46);
        assert_eq!(core.layer, 4.0);
        let icon_packet = hex_bytes(
            "0700000069636f6e206f626a6563740000000000007265640069000020002000000000000204000000000001ffff0000000000000000000040400000",
        );
        let icon = decode_appearance_icon_sections(&icon_packet).unwrap();
        assert_eq!(icon.name, "icon object");
        assert_eq!(icon.description, "");
        assert_eq!(icon.icon_resource_index, 0);
        assert_eq!(icon.icon_state, "red");
        assert_eq!(icon.core_data[0], b'i');
        let combined_bytes = hex_bytes(
            "0d00000069636f6e206f626a6563740000000000007265640069000020002000000000000204000000000001ffff0000000000000000000040400060000000400000000000000000000000000000400000000000ff00ff",
        );
        let combined = decode_appearance_icon_sections(&combined_bytes).unwrap();
        assert_eq!(
            decode_icon_appearance_optional_mask(combined.core_data),
            Ok(0x60)
        );
        assert_eq!(
            decode_icon_overlay_ids(&hex_bytes(
                "66000020002000000000000204000000000001ffff000000000100080000000000000040400000"
            )),
            Ok(vec![8])
        );
        assert_eq!(
            decode_icon_overlay_ids(&hex_bytes(
                "66000020002000000000000204000000000001ffff000000000200080000000a0000000000000040400000"
            )),
            Ok(vec![8, 10])
        );
        assert_eq!(
            decode_icon_underlay_ids(&hex_bytes(
                "66000020002000000000000204000000000001ffff000000000000010008000000000040400000"
            )),
            Ok(vec![8])
        );
        let transform_prefix =
            "6d000020002000000000000204000000000001ffff0000000000000000000040400020";
        for (matrix, expected) in [
            (
                "000000400000000000000000000000000000004000000000",
                [2.0, 0.0, 0.0, 0.0, 2.0, 0.0],
            ),
            (
                "0000803f000000000000a040000000000000803f000080c0",
                [1.0, 0.0, 5.0, 0.0, 1.0, -4.0],
            ),
            (
                "00000000000080bf000000000000803f0000000000000000",
                [0.0, -1.0, 0.0, 1.0, 0.0, 0.0],
            ),
        ] {
            assert_eq!(
                decode_icon_transform(&hex_bytes(&format!("{transform_prefix}{matrix}"))),
                Ok(expected)
            );
        }
        assert_eq!(
            decode_icon_screen_loc(&hex_bytes(
                "73000020002000000000000204020000000001ffff00000000000000000000404043454e5445520000"
            )),
            Ok("CENTER")
        );
        assert_eq!(
            decode_icon_screen_loc(&hex_bytes(
                "73000020002000000000000204020000000001ffff000000000000000000004040312c310000"
            )),
            Ok("1,1")
        );
        assert_eq!(
            encode_appearance_description_payload(decoded).unwrap(),
            appearance
        );
        let assignment = AppearanceAssignment {
            target: AppearanceAssignmentTarget::ClientMob,
            appearance_id: 5,
            reserved: 0,
        };
        assert_eq!(
            decode_appearance_assignment(&hex_bytes("000000000500000000")).unwrap(),
            assignment
        );
        assert_eq!(
            encode_appearance_assignment_payload(assignment),
            hex_bytes("000000000500000000")
        );

        let map = hex_bytes(
            "e70100010001000100013046000000000000000000000000000042010001000004000000000100000073020000000000000000000000000000000000ffffffff000100000000010001000100000001000000000100ffff0000010000000001000201000000000100050000000100000000010000000000000000000000000000",
        );
        let decoded = decode_map_initialization_prefix(&map).unwrap();
        assert_eq!(decoded.little_endian_word, 0x01e7);
        assert_eq!(decoded.big_endian_words, [1, 1, 1, 1, 0x3046]);
        assert_eq!(decoded.opaque_body.len(), 116);
        assert_eq!(encode_map_initialization_prefix_payload(decoded), map);
        assert_eq!(
            decode_map_window_prefix(&map),
            Ok(MapWindowPrefix {
                left_extent: 1,
                right_extent: 1,
                lower_extent: 1,
                upper_extent: 1,
                z_level: 1,
                control_word: 0x3046,
            })
        );
        assert_eq!(decode_initial_mob_appearance_id(&map), Ok(5));
        let checker_stream = hex_bytes("00000000000000000000020000000200000000000000");
        let stream = decode_tile_appearance_stream(&checker_stream).unwrap();
        assert_eq!(stream.header, [0; 10]);
        assert_eq!(stream.encoded_runs, &hex_bytes("020000000200000000000000"));
        assert_eq!(
            encode_tile_appearance_stream_payload(stream),
            checker_stream
        );
        let patterns = [
            (
                "00000000000000000000ffffffff02",
                vec![TileAppearanceOperation::RepeatPrevious {
                    additional_minus_one: 2,
                }],
            ),
            (
                "00000000000000000000020000000000000002000000",
                vec![
                    TileAppearanceOperation::Appearance(2),
                    TileAppearanceOperation::Appearance(0),
                    TileAppearanceOperation::Appearance(2),
                ],
            ),
            (
                "000000000000000000000000000002000000ffffffff00",
                vec![
                    TileAppearanceOperation::Appearance(0),
                    TileAppearanceOperation::Appearance(2),
                    TileAppearanceOperation::RepeatPrevious {
                        additional_minus_one: 0,
                    },
                ],
            ),
            (
                "00000000000000000000020000000300000004000000",
                vec![
                    TileAppearanceOperation::Appearance(2),
                    TileAppearanceOperation::Appearance(3),
                    TileAppearanceOperation::Appearance(4),
                ],
            ),
        ];
        for (hex, operations) in patterns {
            let bytes = hex_bytes(hex);
            let decoded = decode_tile_appearance_operations(&bytes).unwrap();
            assert_eq!(decoded.first_appearance, 0);
            assert_eq!(decoded.operations, operations);
            assert_eq!(encode_tile_appearance_operations(&decoded), bytes);
        }
        let aabb = decode_tile_appearance_operations(&hex_bytes(
            "000000000000000000000000000002000000ffffffff00",
        ))
        .unwrap();
        assert_eq!(
            expand_tile_appearance_operations(&aabb, 4),
            Ok(vec![0, 0, 2, 2])
        );
        for hex in [
            "00000000010000000000000001000000020000000000010000000100000002000000",
            "000000000000000001000000ffffffff00020000000000010000000100000002000000",
            "0000000001000000020000000300000004000000000001000000010000000200000002000000030000000300000004000000",
        ] {
            let bytes = hex_bytes(hex);
            let decoded = decode_area_composition(&bytes, 4).unwrap();
            assert_eq!(encode_area_composition(&decoded).unwrap(), bytes);
        }
        let abcd_area = decode_area_composition(&hex_bytes(
            "0000000001000000020000000300000004000000000001000000010000000200000002000000030000000300000004000000",
        ), 4).unwrap();
        assert_eq!(
            abcd_area.mappings,
            vec![
                AreaInstanceAppearance {
                    instance_id: 0,
                    appearance_id: 1
                },
                AreaInstanceAppearance {
                    instance_id: 1,
                    appearance_id: 2
                },
                AreaInstanceAppearance {
                    instance_id: 2,
                    appearance_id: 3
                },
                AreaInstanceAppearance {
                    instance_id: 3,
                    appearance_id: 4
                },
            ]
        );

        let bounds = [3, 3, 15, 15, 7, 7, 5, 5, 1, 1, 1, 1];
        let encoded_bounds = hex_bytes("030003000f000f0007000700050005000100010001000100");
        assert_eq!(decode_view_bounds(&encoded_bounds).unwrap(), bounds);
        assert_eq!(encode_view_bounds_payload(bounds), encoded_bounds);
    }

    #[test]
    fn differential_map_and_appearance_probe_bodies_round_trip_losslessly() {
        let two_by_one = hex_bytes(
            "e70000010000000000013046000000000000000000000000000042000000000004000000000100000073020000000000000000000000000000000000ffffffff000100000000010000000000000001000000000100ffff0000010000000001000201000000000100050000000100000000010000000000000000000000000000",
        );
        let one_by_two = hex_bytes(
            "e70000000000000100013046000000000000000000000000000042000000000004000000000100000073020000000000000000000000000000000000ffffffff000100000000010000000000000001000000000100ffff0000010000000001000201000000000100050000000100000000010000000000000000000000000000",
        );
        let x = decode_map_initialization_prefix(&two_by_one).unwrap();
        let y = decode_map_initialization_prefix(&one_by_two).unwrap();
        assert_eq!(x.big_endian_words, [1, 0, 0, 1, 0x3046]);
        assert_eq!(y.big_endian_words, [0, 0, 1, 1, 0x3046]);
        assert_eq!(encode_map_initialization_prefix_payload(x), two_by_one);
        assert_eq!(encode_map_initialization_prefix_payload(y), one_by_two);

        let appearance = hex_bytes(
            "00000000617070656172616e63652070726f626520747572660000ffff00000061000020002000000000000401000000000001ffff00000000000000000000f04000cc020000090500fcff000000001234567f0300",
        );
        let decoded = decode_appearance_description(&appearance).unwrap();
        assert_eq!(decoded.appearance_id, 0);
        assert_eq!(decoded.name, "appearance probe turf");
        assert_eq!(decoded.core_data.len(), 53);
        assert_eq!(
            encode_appearance_description_payload(decoded).unwrap(),
            appearance
        );
    }

    #[test]
    fn classifies_headless_post_init_map_updates() {
        let initial = hex_bytes("e70000010000000000013046");
        let appearance_change = hex_bytes("01000000000100000000010006000000000000000000");
        let move_to_two = hex_bytes(
            "030100010001304600000000000000000000000000004201000000000100000000010001000000000001000000000100ffff00000000000000000000",
        );
        let move_to_three = hex_bytes(
            "030200010001304600000000000000000000000000004202000000000100000000010002000000000001000000000100ffff00000000000000000000",
        );
        assert_eq!(
            classify_map_update(&initial),
            Ok(MapUpdateForm::Initialization)
        );
        assert_eq!(
            classify_map_update(&appearance_change),
            Ok(MapUpdateForm::AppearanceChange)
        );
        assert_eq!(
            classify_map_update(&move_to_two),
            Ok(MapUpdateForm::SpatialChange)
        );
        assert_eq!(
            classify_map_update(&move_to_three),
            Ok(MapUpdateForm::SpatialChange)
        );
        // Three repeated fields track destination x-1 in this 3x1 fixture.
        assert_eq!(move_to_two.len(), 60);
        assert_eq!(move_to_three.len(), 60);
        assert_eq!(move_to_two[1], 1);
        assert_eq!(move_to_three[1], 2);
        let differences: Vec<_> = move_to_two
            .iter()
            .zip(&move_to_three)
            .enumerate()
            .filter_map(|(index, (left, right))| (left != right).then_some(index))
            .collect();
        assert_eq!(differences, [1, 23, 35]);
        for index in differences {
            assert_eq!(move_to_two[index], 1);
            assert_eq!(move_to_three[index], 2);
        }
        assert_eq!(
            decode_spatial_update_coordinates(&move_to_two),
            Ok(SpatialUpdateCoordinates {
                x_minus_one: 1,
                y_minus_one: 0
            })
        );
        let move_y = hex_bytes(
            "050100010001304600000000000000000000000000004201000100000100000000010001000100000001000000000100ffff00000000000000000000",
        );
        assert_eq!(
            decode_spatial_update_coordinates(&move_y),
            Ok(SpatialUpdateCoordinates {
                x_minus_one: 1,
                y_minus_one: 1
            })
        );

        let create = hex_bytes(
            "01000100000000020001000000000001000000000200ffff0000010000000002000201000000000200040000000100000000020000000000000000000000000000",
        );
        let delete = hex_bytes("010100000000020000000000000000000000");
        assert_eq!(create.len(), 65);
        assert_eq!(delete.len(), 18);
        let removals = decode_atom_removal_batch(&delete).unwrap();
        assert_eq!(
            decode_atom_removal_record(removals.records),
            Ok(AtomRemovalRecord {
                slot: 0,
                reference: 2
            })
        );
        let batch = decode_atom_creation_batch(&create).unwrap();
        assert_eq!(batch.record_count, 1);
        assert_eq!(
            decode_atom_creation_record_fields(batch.records),
            Ok(AtomCreationRecordFields {
                slot: 0,
                reference: 2,
                x_minus_one: 1,
                y_minus_one: 0,
                direction: 2,
                appearance_id: 4,
            })
        );
        assert_eq!(encode_atom_creation_batch_payload(batch).unwrap(), create);
        assert_eq!(
            decode_appearance_reassignment_fields(&hex_bytes(
                "01000000000100000000020008000000000000000000"
            )),
            Ok(AppearanceReassignmentFields {
                reference: 2,
                appearance_id: 8
            })
        );
        assert_eq!(
            decode_object_spatial_update_fields(&hex_bytes(
                "01000100000000020001000000000001000000000200ffff00000000000000000000"
            )),
            Ok(ObjectSpatialUpdateFields {
                reference: 2,
                x_minus_one: 1,
                y_minus_one: 0
            })
        );
        assert_eq!(
            decode_direction_update_fields(&hex_bytes(
                "0100000001000000000200040100000000020007000000000000000000"
            )),
            Ok(DirectionUpdateFields {
                reference: 2,
                direction: 4,
                appearance_id: 7
            })
        );
        assert_eq!(
            decode_combined_object_update_fields(&hex_bytes(
                "01000100000000020001000100000001000000000200ffff000001000000000200040100000000020007000000000000000000"
            )),
            Ok(CombinedObjectUpdateFields {
                reference: 2,
                x_minus_one: 1,
                y_minus_one: 1,
                direction: 4,
                appearance_id: 7
            })
        );
        assert_eq!(
            decode_viewport_delta_code(&hex_bytes("0801010d0000000000000000000000")),
            Ok(13)
        );
        assert_eq!(
            decode_viewport_initial_index(&hex_bytes(
                "0901030000000001000500000001180000000000000000000000"
            )),
            Ok(24)
        );
        assert_eq!(
            decode_view_dimensions(&hex_bytes(
                "0700070011000f0009000700050003000200020002000200"
            )),
            Ok((5, 3))
        );
        let rectangular = hex_bytes("0700070011000f0009000700050003000200020002000200");
        let layout = decode_view_layout(&rectangular).unwrap();
        assert_eq!(layout.world_width, 7);
        assert_eq!(layout.world_height, 7);
        assert_eq!(layout.outer_span, [17, 15]);
        assert_eq!(layout.padded_span, [9, 7]);
        assert_eq!(layout.view_size, [5, 3]);
        assert_eq!(layout.overscan.leading, [2, 2]);
        assert_eq!(layout.overscan.trailing, [2, 2]);
        assert_eq!(encode_view_layout_payload(layout), rectangular);
    }

    #[test]
    fn decodes_client_visible_membership_updates() {
        let screen_bytes = hex_bytes("010900000000000100");
        let screen = decode_screen_update(&screen_bytes).unwrap();
        assert_eq!(screen.operation, 1);
        assert_eq!(screen.data, &hex_bytes("00000000000100"));
        let add_bytes = hex_bytes("0000000007000000070d0000000000");
        let add = decode_client_image_add(&add_bytes).unwrap();
        assert_eq!(add.image_handle, 0);
        assert_eq!(add.appearance_id, 7);
        assert_eq!(decode_client_image_remove(&hex_bytes("00000000")), Ok(0));
        assert_eq!(decode_client_image_tile_index(&add_bytes), Ok(13));
        let batch_bytes = hex_bytes("020e000200000000020004000000021c000201000000030006000000");
        let batch = decode_screen_updates(&batch_bytes).unwrap();
        assert_eq!(batch.len(), 2);
        assert_eq!(batch[0].operation, 2);
        assert_eq!(batch[1].operation, 2);
        assert_eq!(
            decode_screen_addition(batch[1]),
            Ok(ScreenAddition {
                control_word: 2,
                screen_index: 1,
                reference: 3,
                appearance_id: 6,
            })
        );
        let animation = decode_animation_update(&hex_bytes(
            "02020000000400000000000101000a0000000b00000000007041010000004000020000000000",
        ))
        .unwrap();
        assert_eq!(animation.reference, 4);
        assert_eq!(animation.from_appearance, Some(10));
        assert_eq!(animation.to_appearance, Some(11));
        assert_eq!(animation.duration, Some(15.0));
        assert_eq!(animation.loop_count, Some(1));
        assert_eq!(animation.easing, Some(0x40));
        assert_eq!(animation.flags, Some(0));
        assert_eq!(animation.sequence, Some(2));

        let object_image = hex_bytes("000000000700000001000000000000");
        let mob_image = hex_bytes("010000000800000002000000000000");
        assert_eq!(
            decode_client_image_add(&object_image).unwrap().image_handle,
            0
        );
        assert_eq!(
            decode_client_image_location(&object_image),
            Ok(ClientImageLocation {
                selector: 1,
                value: 0,
                reserved: 0,
            })
        );
        assert_eq!(decode_client_image_add(&mob_image).unwrap().image_handle, 1);
        assert_eq!(
            decode_client_image_location(&mob_image),
            Ok(ClientImageLocation {
                selector: 2,
                value: 0,
                reserved: 0,
            })
        );

        let parallel = hex_bytes(
            "020000000002000000a0c0010200040000000900000000004041010000008000010000000000090000000a0000000000004101000000000400000000020000000000",
        );
        assert_eq!(
            decode_parallel_animation_continuation(&parallel),
            Ok(ParallelAnimationContinuation {
                from_appearance: 9,
                to_appearance: 10,
                duration: 8.0,
                loop_count: 1,
                easing: 0,
                flags: 4,
                sequence: 0,
                chain_index: 2,
                reserved: 0,
            })
        );
    }

    #[test]
    fn preserves_appearance_effect_section_boundaries() {
        let render_bytes = hex_bytes(
            "0b00000070726f626500000000000072656400700070726f62650060003000000000000204300000000001ffff000000000000000000004040008010000070726f62652d736f75726365002a70726f62652d74617267657400",
        );
        let render = decode_appearance_icon_sections(&render_bytes).unwrap();
        assert_eq!(render.appearance_id, 11);
        assert_eq!(render.name, "probe");
        assert_eq!(render.icon_state, "red");
        assert!(
            render
                .core_data
                .windows(4)
                .any(|word| word == [0x80, 0x10, 0, 0])
        );
        assert!(render.core_data.ends_with(b"probe-source\0*probe-target\0"));

        let outline_bytes = hex_bytes(
            "0c00000070726f626500000000000072656400700070726f62650060003000000000000204300000000001ffff0000000000000000000040400080180000010201000000002300000040123456ff000070726f62652d736f75726365002a70726f62652d74617267657400",
        );
        let outline = decode_appearance_icon_sections(&outline_bytes).unwrap();
        assert!(
            outline
                .core_data
                .windows(4)
                .any(|word| word == [0x80, 0x18, 0, 0])
        );
        assert!(
            outline
                .core_data
                .windows(3)
                .any(|rgb| rgb == [0x12, 0x34, 0x56])
        );

        let isolated_outline = hex_bytes(
            "0600000070726f62650000000000007265640070000020002000000000000204000000000001ffff000000000000000000004040008008000001020100000000230000803f112233ff0000",
        );
        let isolated = decode_appearance_icon_sections(&isolated_outline).unwrap();
        let filter = decode_icon_filter_header(&isolated.core_data[34..]).unwrap();
        assert_eq!(filter.count, 1);
        assert_eq!(filter.first_type, 2);
        assert_eq!(encode_icon_filter_block(filter), &isolated.core_data[34..]);
        assert_eq!(
            decode_single_outline_filter(&isolated.core_data[34..]),
            Ok(OutlineFilterRecord {
                common: [1, 0, 0, 0, 0],
                parameter_mask: 0x23,
                size: 1.0,
                color: [0x11, 0x22, 0x33],
                alpha: 0xff,
                reserved: 0,
            })
        );
        assert_eq!(
            decode_single_blur_filter(&hex_bytes("8008000001010100000000010000803f")),
            Ok(BlurFilterRecord {
                common: [1, 0, 0, 0, 0],
                parameter_mask: 1,
                size: 1.0,
            })
        );
        let shadow = decode_single_drop_shadow_filter(&hex_bytes(
            "80080000010301000000001f00004040123456ff0000803f0000004000000000",
        ))
        .unwrap();
        assert_eq!(shadow.size, 3.0);
        assert_eq!(shadow.color, [0x12, 0x34, 0x56]);
        assert_eq!((shadow.x, shadow.y), (1.0, 2.0));
        assert_eq!(shadow.trailing_word, 0);

        let color = decode_single_color_matrix_filter(&hex_bytes(
            "8008000001090100000000a004000000009190903d00000000000000000000000000000000d1d0503e00000000000000000000000000000000adacac3e000000000000000000000000000000000000803f00000000000000000000000000000000",
        ))
        .unwrap();
        assert_eq!(color.common, [1, 0, 0, 0, 0]);
        assert_eq!(color.matrix.len(), 20);

        let pair = decode_blur_shadow_filter_pair(&hex_bytes(
            "801800000201010000000001000040400301000000001f00008040abcdefff00000040000080bf00000000",
        ))
        .unwrap();
        assert_eq!(pair.0.size, 3.0);
        assert_eq!(pair.1.size, 4.0);
        assert_eq!(pair.1.color, [0xab, 0xcd, 0xef]);
        assert_eq!((pair.1.x, pair.1.y), (2.0, -1.0));

        let blur_animation = decode_animation_update(&hex_bytes(
            "0200000000020000000000010100060000000700000000004041010000004000010000000000",
        ))
        .unwrap();
        assert_eq!(blur_animation.reference, 2);
        assert_eq!(blur_animation.from_appearance, Some(6));
        assert_eq!(blur_animation.to_appearance, Some(7));
        assert_eq!(blur_animation.duration, Some(12.0));
        assert_eq!(blur_animation.easing, Some(0x40));
        assert_eq!(blur_animation.sequence, Some(1));

        let outline_animation = decode_animation_update(&hex_bytes(
            "0200000000020000000000010100080000000900000000002041010000000000020000000000",
        ))
        .unwrap();
        assert_eq!(outline_animation.from_appearance, Some(8));
        assert_eq!(outline_animation.to_appearance, Some(9));
        assert_eq!(outline_animation.duration, Some(10.0));
        assert_eq!(outline_animation.sequence, Some(2));

        let maptext_bytes = hex_bytes(
            "1200000070726f6265000000000000726564007000414243440050002800000000000204000000000001ffff000000000000000000004040008008000001090100000000a004000000009190903d00000000000000000000000000000000d1d0503e00000000000000000000000000000000adacac3e000000000000000000000000000000000000803f00000000000000000000000000000000",
        );
        let maptext = decode_appearance_icon_sections(&maptext_bytes).unwrap();
        assert_eq!(
            decode_icon_maptext(maptext.core_data),
            Ok(IconMaptext {
                text: "ABCD",
                width: 80,
                height: 40,
            })
        );
    }

    #[test]
    fn resource_reply_encoders_reproduce_miss_capture() {
        let id = 0x9b76_a5e4;
        assert_eq!(
            encode_resource_metadata_payload(id, "probe-resource-v1.txt", 45).unwrap(),
            hex_bytes(
                "e4a5769bffffffff0000000002000000012d0000000070726f62652d7265736f757263652d76312e747874002323616374696f6e3d6c6f61645f7273630000"
            )
        );
        let content = b"RustyDream BYOND 516.1687 resource probe v1.\n";
        assert_eq!(
            encode_resource_content_payload(id, content),
            hex_bytes(
                "e4a5769bffffffff0100000002000000000000005275737479447265616d2042594f4e44203531362e31363837207265736f757263652070726f62652076312e0a"
            )
        );

        let metadata_packet =
            encode_resource_metadata_payload(id, "probe-resource-v1.txt", 45).unwrap();
        let metadata = decode_resource_metadata_payload(&metadata_packet).unwrap();
        assert_eq!(metadata.resource_id, id);
        assert_eq!(metadata.part_index, 0);
        assert_eq!(metadata.part_count, 2);
        assert_eq!(metadata.metadata_kind, 1);
        assert_eq!(metadata.content_len, 45);
        assert_eq!(metadata.filename, "probe-resource-v1.txt");
        assert_eq!(metadata.action, "##action=load_rsc");

        let content_packet = encode_resource_content_payload(id, content);
        let decoded_content = decode_resource_content_payload(&content_packet).unwrap();
        assert_eq!(decoded_content.part_index, 1);
        assert_eq!(decoded_content.part_count, 2);
        assert_eq!(decoded_content.opaque_word, 0);
        assert_eq!(decoded_content.content, content);
    }

    #[test]
    fn client_resource_registration_is_a_strict_u32le() {
        assert_eq!(encode_client_resource_registration_payload(0), [0; 4]);
        assert_eq!(encode_client_resource_registration_payload(1), [1, 0, 0, 0]);
        assert_eq!(decode_client_resource_registration(&[1, 0, 0, 0]), Ok(1));
        assert!(decode_client_resource_registration(&[0; 3]).is_err());
        assert!(decode_client_resource_registration(&[0; 5]).is_err());
    }

    #[test]
    fn server_disconnect_codes_are_strict_u16le() {
        for (payload, code) in [
            ([0, 0], ServerDisconnectCode::Clean),
            ([2, 0], ServerDisconnectCode::RejectedPacket),
            ([6, 0], ServerDisconnectCode::InvalidInitialization),
            ([11, 0], ServerDisconnectCode::InvalidChecksum),
            ([0x34, 0x12], ServerDisconnectCode::Unknown(0x1234)),
        ] {
            assert_eq!(decode_server_disconnect(&payload), Ok(code));
            assert_eq!(encode_server_disconnect_payload(code), payload);
        }
        assert!(decode_server_disconnect(&[0]).is_err());
        assert!(decode_server_disconnect(&[0, 0, 0]).is_err());
        let rejection = HandshakeRejection {
            reason: HandshakeRejectionReason::BaselineTooShort,
            minimum_version: 490,
        };
        assert_eq!(
            encode_handshake_rejection_payload(rejection),
            [5, 0, 0xea, 1, 0, 0]
        );
        assert_eq!(
            decode_handshake_rejection(&[5, 0, 0xea, 1, 0, 0]),
            Ok(rejection)
        );
        assert!(rejection.closes_session());
        assert!(ServerDisconnectCode::Unknown(0xffff).closes_session());

        let unknown = HandshakeRejection {
            reason: HandshakeRejectionReason::Unknown(0x1234),
            minimum_version: 0x5566_7788,
        };
        assert_eq!(
            decode_handshake_rejection(&encode_handshake_rejection_payload(unknown)),
            Ok(unknown)
        );
    }

    #[test]
    fn compressed_resource_encoders_match_headless_multi_resource_metadata() {
        let metadata = encode_compressed_resource_metadata_payload(
            0xe5ef_4167,
            3,
            658_363,
            "resources",
            658_586,
        )
        .unwrap();
        assert_eq!(
            metadata,
            hex_bytes(
                "6741efe5ffffffff000000000300000001bb0b0a000a7265736f7572636573002323616374696f6e3d6c6f61645f72736300019a0c0a00"
            )
        );
        let decoded = decode_compressed_resource_metadata_payload(&metadata).unwrap();
        assert_eq!(decoded.header.transfer_id, 0xe5ef_4167);
        assert_eq!(decoded.header.part_count, 3);
        assert_eq!(decoded.uncompressed_len, 658_363);
        assert_eq!(decoded.compressed_len, 658_586);

        let chunk = vec![0x5a; RESOURCE_COMPRESSED_CHUNK_MAX];
        let part = encode_compressed_resource_part_payload(0xe5ef_4167, 1, 3, &chunk);
        let decoded = decode_resource_content_payload(&part).unwrap();
        assert_eq!(decoded.part_index, 1);
        assert_eq!(decoded.part_count, 3);
        assert_eq!(decoded.content, chunk);
        let frame = encode_large_server_frame(RESOURCE_EXCHANGE_TYPE, &part, 0x5488_e1c8).unwrap();
        assert_eq!(
            u16::from_be_bytes(frame[..2].try_into().unwrap()),
            LARGE_FRAME_TYPE
        );
    }

    #[test]
    fn early_resource_placeholder_is_exact() {
        assert_eq!(
            decode_early_resource_placeholder(&EARLY_RESOURCE_PLACEHOLDER_PAYLOAD),
            Ok(())
        );
        let mut wrong = EARLY_RESOURCE_PLACEHOLDER_PAYLOAD;
        wrong[12] = 0;
        assert!(decode_early_resource_placeholder(&wrong).is_err());
        assert!(decode_early_resource_placeholder(&wrong[..24]).is_err());
    }

    #[test]
    fn resource_v4_proves_metadata_length_is_content_length() {
        let id = 0xbf88_6d72;
        let encoded = encode_resource_metadata_payload(id, "probe-resource-v4.txt", 64).unwrap();
        assert_eq!(
            encoded,
            hex_bytes(
                "726d88bfffffffff000000000200000001400000000070726f62652d7265736f757263652d76342e747874002323616374696f6e3d6c6f61645f7273630000"
            )
        );
        assert_eq!(
            decode_resource_metadata_payload(&encoded)
                .unwrap()
                .content_len,
            64
        );

        let request = ResourceRequest {
            resource_id: id,
            sentinel: u32::MAX,
            reserved_prefix: 0,
            part_index: 1,
            reserved_suffix: [0; 2],
        };
        assert_eq!(
            decode_resource_request(&encode_resource_request_payload(request)),
            Ok(request)
        );
        let advertisement = ResourceCacheAdvertisement {
            resource_id: id,
            resource_type: 0,
        };
        assert_eq!(
            decode_single_resource_cache_entry(&encode_single_resource_cache_entry(advertisement)),
            Ok(advertisement)
        );
        let second = ResourceCacheAdvertisement {
            resource_id: 0xfc88_f994,
            resource_type: 0,
        };
        let multi = hex_bytes("726d88bf0094f988fc00");
        assert_eq!(
            decode_resource_cache_advertisements(&multi).unwrap(),
            vec![advertisement, second]
        );
        assert_eq!(
            encode_resource_cache_advertisements(&[advertisement, second]),
            multi
        );
        assert!(decode_resource_cache_advertisements(&multi[..9]).is_err());
        assert_eq!(
            decode_resource_cache_advertisements(&hex_bytes("a37a603f06")).unwrap(),
            vec![ResourceCacheAdvertisement {
                resource_id: 0x3f60_7aa3,
                resource_type: 6,
            }]
        );

        let first_name_packet = hex_bytes("0000000070726f62652d7265736f757263652d76342e74787400");
        let second_name_packet = hex_bytes("0100000070726f62652d7265736f757263652d76352e74787400");
        let first_name = decode_resource_name(&first_name_packet).unwrap();
        let second_name = decode_resource_name(&second_name_packet).unwrap();
        assert_eq!(first_name.registration_index, 0);
        assert_eq!(second_name.registration_index, 1);
    }

    #[test]
    fn large_png_metadata_exposes_three_part_transfer_header() {
        let payload = hex_bytes(
            "907a6896ffffffff000000000300000001bb0b0a000a7265736f7572636573002323616374696f6e3d6c6f61645f72736300019a0c0a00",
        );
        let compressed = decode_compressed_resource_metadata_payload(&payload).unwrap();
        assert_eq!(compressed.header.part_count, 3);
        assert_eq!(compressed.uncompressed_len, 658_363);
        assert_eq!(compressed.namespace, "resources");
        assert_eq!(compressed.action, "##action=load_rsc");
        assert_eq!(compressed.compression, 1);
        assert_eq!(compressed.compressed_len, 658_586);
        assert_eq!(
            decode_resource_transfer_header(&payload).unwrap(),
            ResourceTransferHeader {
                transfer_id: 0x9668_7a90,
                sentinel: u32::MAX,
                part_index: 0,
                part_count: 3,
            }
        );
        assert!(decode_resource_metadata_payload(&payload).is_err());
        assert_eq!(
            u32::from_le_bytes(payload[17..21].try_into().unwrap()),
            658_363
        );
        assert_eq!(
            decode_large_server_frame_header(&hex_bytes("009f0007fe15")).unwrap(),
            LargeServerFrameHeader {
                packet_type: RESOURCE_EXCHANGE_TYPE,
                encoded_len: 523_797,
            }
        );
        let large_plaintext = vec![0x5a; 70_000];
        let encoded =
            encode_large_server_frame(RESOURCE_EXCHANGE_TYPE, &large_plaintext, 0x5488_e1c8)
                .unwrap();
        assert_eq!(&encoded[..10], &hex_bytes("00a00006009f00011171"));
        let mut with_tail = encoded.clone();
        with_tail.extend_from_slice(b"tail");
        let (kind, decoded, tail) =
            decode_large_server_frame(&with_tail, 0x5488_e1c8, 70_001).unwrap();
        assert_eq!(kind, RESOURCE_EXCHANGE_TYPE);
        assert_eq!(decoded, large_plaintext);
        assert_eq!(tail, b"tail");
        assert!(matches!(
            decode_large_server_frame(&encoded, 0x5488_e1c8, 70_000),
            Err(DecodeError::FrameTooLarge { .. })
        ));
        assert!(matches!(
            decode_large_server_frame(&encoded[..encoded.len() - 1], 0x5488_e1c8, 70_001),
            Err(DecodeError::Incomplete { needed: 1 })
        ));
        let part_one_prefix = hex_bytes("907a6896ffffffff010000000300000000000000");
        let part_two_prefix = hex_bytes("907a6896ffffffff020000000300000000000000");
        assert_eq!(
            decode_resource_transfer_header(&part_one_prefix)
                .unwrap()
                .part_index,
            1
        );
        assert_eq!(
            decode_resource_transfer_header(&part_two_prefix)
                .unwrap()
                .part_index,
            2
        );
    }

    #[test]
    fn resource_bundle_entries_round_trip_and_preserve_transformed_fields() {
        let first = ResourceBundleEntry {
            outer_kind: 1,
            resource_type: 0x86,
            resource_id: 0x3f3e_4605,
            opaque_words: [0x6a8f_52bc, 0x6a8f_5118],
            content_len: 4,
            name: "large-resource.png",
            content: &[1, 2, 3, 4],
        };
        let second = ResourceBundleEntry {
            outer_kind: 1,
            resource_type: 0,
            resource_id: 0xbf88_6d72,
            opaque_words: [1, 2],
            content_len: 3,
            name: "probe.txt",
            content: b"abc",
        };
        let mut bundle = encode_resource_bundle_entry(first).unwrap();
        bundle.extend_from_slice(&encode_resource_bundle_entry(second).unwrap());
        assert_eq!(
            decode_resource_bundle(&bundle).unwrap(),
            vec![first, second]
        );
        assert!(first.is_transformed());
        assert_eq!(first.base_resource_type(), 6);
        let dmi = ResourceBundleEntry {
            resource_type: 0x83,
            resource_id: 0x51e1_f294,
            ..first
        };
        assert!(dmi.is_transformed());
        assert_eq!(dmi.base_resource_type(), 3);
        assert!(!second.is_transformed());
        assert!(decode_resource_bundle_entry(&bundle[..bundle.len() - 1]).is_ok());
        let first_len = encode_resource_bundle_entry(first).unwrap().len();
        assert!(decode_resource_bundle_entry(&bundle[..first_len - 1]).is_err());
    }

    #[test]
    fn resource_name_codec_reproduces_hit_and_miss_capture() {
        let payload = hex_bytes("0000000070726f62652d7265736f757263652d76312e74787400");
        let decoded = decode_resource_name(&payload).unwrap();
        assert_eq!(decoded.registration_index, 0);
        assert_eq!(decoded.filename, "probe-resource-v1.txt");
        assert_eq!(
            encode_resource_name_payload(decoded.registration_index, decoded.filename).unwrap(),
            payload
        );
        assert!(decode_resource_name(b"\0\0\0\0unterminated").is_err());
        assert!(encode_resource_name_payload(0, "bad\0name").is_err());
    }

    #[test]
    fn browser_content_codec_reproduces_hit_and_miss_capture() {
        let payload = hex_bytes(
            "3c68746d6c3e3c626f64793e5245534f555243452050524f42450a2020202020202020202020203c6120687265663d2762796f6e643a2f2f3f7265736f757263655f70726f62653d636c69636b6564273e636c69636b3c2f613e0a2020202020202020202020203c2f626f64793e3c2f68746d6c3e0077696e646f773d7265736f757263655f70726f62653b73697a653d333230783230300000",
        );
        let decoded = decode_browser_content(&payload).unwrap();
        assert!(decoded.html.starts_with(b"<html><body>RESOURCE PROBE"));
        assert_eq!(decoded.options, b"window=resource_probe;size=320x200");
        assert_eq!(decoded.operation, 0);
        assert_eq!(
            encode_browser_content_payload(decoded.html, decoded.options, decoded.operation)
                .unwrap(),
            payload
        );
        assert!(decode_browser_content(b"html\0options\0").is_err());
        assert!(encode_browser_content_payload(b"bad\0html", b"window=x", 0).is_err());

        let close = hex_bytes("0077696e646f773d70726f62652d62726f777365720001");
        let decoded_close = decode_browser_content(&close).unwrap();
        assert!(decoded_close.is_close());
        assert_eq!(
            encode_browser_content_payload(
                decoded_close.html,
                decoded_close.options,
                decoded_close.operation,
            )
            .unwrap(),
            close
        );
    }

    #[test]
    fn targeted_output_and_winset_match_headless_516_1687_probe() {
        let output = hex_bytes("54415247455420616c7068610a0070726f62652e6f757470757400");
        assert_eq!(
            decode_targeted_output(&output),
            Ok(TargetedOutput {
                text: b"TARGET alpha\n",
                control: b"probe.output",
            })
        );
        assert_eq!(
            encode_targeted_output_payload(b"TARGET alpha\n", b"probe.output").unwrap(),
            output
        );

        let winset = hex_bytes(
            "70726f62652d636f6e74726f6c00746578743d57494e53455420616c7068613b69732d76697369626c653d7472756500",
        );
        let decoded = decode_winset_command(&winset).unwrap();
        assert_eq!(decoded.control, b"probe-control");
        assert_eq!(decoded.parameters, b"text=WINSET alpha;is-visible=true");
        assert_eq!(
            encode_winset_command_payload(decoded.control, decoded.parameters).unwrap(),
            winset
        );
        assert!(decode_targeted_output(b"text\0unterminated").is_err());
    }

    #[test]
    fn interface_definition_matches_default_and_custom_516_1687_forms() {
        let empty = decode_interface_definition(&[0, 0, 0, 0]).unwrap();
        assert_eq!(empty.definition, b"");
        assert_eq!(empty.encoding, InterfaceDefinitionEncoding::Default);
        assert_eq!(empty.mode(), InterfaceDefinitionMode::Default);
        assert_eq!(INTERFACE_DEFINITION_RESERVED_WORD, 0);
        assert_eq!(
            encode_interface_definition_encoding_with_limit(
                InterfaceDefinitionEncoding::Default,
                0
            )
            .unwrap(),
            [0, 0, 0, 0]
        );

        let definition = b"macro \"movement\"\n\telem \"North+REP\"\n\t\tcommand = .north\n";
        let payload = encode_interface_definition_payload(definition);
        let decoded = decode_interface_definition(&payload).unwrap();
        assert_eq!(decoded.definition, definition);
        assert_eq!(decoded.mode(), InterfaceDefinitionMode::RawDmf);
        assert_eq!(
            decoded.encoding,
            InterfaceDefinitionEncoding::Text(std::str::from_utf8(definition).unwrap())
        );
        let with_hub = encode_world_interface_payload(definition, "Probe.interfaceprobe");
        assert!(with_hub.ends_with(b"\0Probe.interfaceprobe\0\0\0"));
        let decoded_hub = decode_interface_definition(&with_hub).unwrap();
        assert_eq!((decoded_hub.definition, decoded_hub.hub), (&definition[..], "Probe.interfaceprobe"));
        assert_eq!(decoded.hub, "");
        let legacy = decode_interface_definition(&[0xff, 0, 0, 0, 0]).unwrap();
        assert_eq!(
            legacy.encoding,
            InterfaceDefinitionEncoding::LegacyBytes(&[0xff])
        );
        assert_eq!(
            encode_interface_definition_payload_with_limit(&[0xff], 1).unwrap(),
            [0xff, 0, 0, 0, 0]
        );
        assert!(matches!(
            decode_interface_definition_with_limit(&payload, definition.len() - 1),
            Err(DecodeError::FrameTooLarge { .. })
        ));
        assert!(matches!(
            encode_interface_definition_payload_with_limit(definition, definition.len() - 1),
            Err(crate::codec::WireError::LengthLimit { .. })
        ));
        assert!(decode_interface_definition(&[0, 0, 0]).is_err());
        for reserved in 1_u32..=32 {
            let mut invalid = b"dmf".to_vec();
            invalid.extend_from_slice(&reserved.to_le_bytes());
            assert!(decode_interface_definition(&invalid).is_err());
        }
    }

    #[test]
    fn tick_interval_matches_fps_and_tick_lag_differentials() {
        assert_eq!(
            decode_tick_interval(&hex_bytes("6400000064000000")),
            Ok(TickInterval::duplicated(100))
        );
        assert_eq!(
            decode_tick_interval(&hex_bytes("3200000032000000")),
            Ok(TickInterval::duplicated(50))
        );
        assert_eq!(
            decode_tick_interval(&hex_bytes("c8000000c8000000")),
            Ok(TickInterval::duplicated(200))
        );
        assert_eq!(
            encode_tick_interval_payload(TickInterval::duplicated(50)),
            [0x32, 0, 0, 0, 0x32, 0, 0, 0]
        );
        let divergent = decode_tick_interval(&hex_bytes("6400000032000000")).unwrap();
        assert_eq!(divergent.base_milliseconds, 100);
        assert_eq!(divergent.runtime_milliseconds, Some(50));
        assert_eq!(divergent.effective_milliseconds(), 50);
        let zero_fallback = decode_tick_interval(&hex_bytes("6400000000000000")).unwrap();
        assert_eq!(zero_fallback.effective_milliseconds(), 100);
        assert_eq!(
            decode_tick_interval(&hex_bytes("64000000")).unwrap(),
            TickInterval {
                base_milliseconds: 100,
                runtime_milliseconds: None,
            }
        );
        assert!(decode_tick_interval(&[0; 7]).is_err());
    }

    #[test]
    fn icon_dimensions_match_world_icon_size_differential() {
        let default = IconDimensions {
            width: 32,
            height: 32,
            control: IconDimensionControl(0),
        };
        assert_eq!(
            decode_icon_dimensions(&hex_bytes("200020000000")),
            Ok(default)
        );
        assert_eq!(
            encode_icon_dimensions_payload(default),
            [0x20, 0, 0x20, 0, 0, 0]
        );
        assert_eq!(
            decode_icon_dimensions(&hex_bytes("400040000000")),
            Ok(IconDimensions {
                width: 64,
                height: 64,
                control: IconDimensionControl(0),
            })
        );
        let controlled = decode_icon_dimensions(&hex_bytes("200020000180")).unwrap();
        assert_eq!(controlled.control.layout_mode(), 1);
        assert!(!controlled.control.native_icons());
    }

    #[test]
    fn phase_packets_expose_interface_and_resource_differentials() {
        let none = decode_server_phase_two_516_1687(&hex_bytes(
            "00000100000100000000000040a100000402ea01000000436f6d6d616e647300ff9706000004020000",
        ))
        .unwrap();
        assert!(!none.custom_click_handler);
        assert_eq!(none.initialization_resource_count, 0);
        assert!(!none.icon_resource_present);
        assert_eq!(none.feature_flags, 0xa140);

        let one = decode_server_phase_two_516_1687(&hex_bytes(
            "00000100000100000100000040a300000402ea01000000436f6d6d616e647300ff9706000004020000",
        ))
        .unwrap();
        assert!(!one.custom_click_handler);
        assert_eq!(one.initialization_resource_count, 1);
        assert_eq!(one.feature_flags, 0xa340);

        let custom = decode_server_phase_two_516_1687(&hex_bytes(
            "01000100000100000100000044a300000402ea01000000436f6d6d616e647300ff9706000004020000",
        ))
        .unwrap();
        assert!(custom.custom_click_handler);
        assert_eq!(custom.initialization_resource_count, 1);
        assert_eq!(custom.feature_flags, 0xa344);

        let authenticated = decode_server_phase_two_516_1687(&hex_bytes(
            "000001000001000000000000402100000402ea01000000436f6d6d616e647300ff9706000004020000",
        ))
        .unwrap();
        assert_eq!(authenticated.feature_flags, 0x2140);

        let north = decode_server_phase_two_516_1687(&hex_bytes(
            "00000100000100000000000040a300000402ea01000000436f6d6d616e647300ff9706000004020000",
        ))
        .unwrap();
        assert!(!north.custom_click_handler);
        assert_eq!(north.feature_flags, 0xa340);

        let click = decode_server_phase_two_516_1687(&hex_bytes(
            "01000100000100000000000044a300000402ea01000000436f6d6d616e647300ff9706000004020000",
        ))
        .unwrap();
        assert!(click.custom_click_handler);
        assert_eq!(click.feature_flags, 0xa344);

        let icon = decode_server_phase_two_516_1687(&hex_bytes(
            "00000101000100000100000000a300000402ea01000000436f6d6d616e647300ff9706000004020000",
        ))
        .unwrap();
        assert!(icon.icon_resource_present);
        assert_eq!(icon.initialization_resource_count, 1);

        let absent_bytes = hex_bytes("ffffffff000000");
        let absent = decode_server_phase_three_516_1687(&absent_bytes).unwrap();
        assert_eq!(absent.interface_resource_id, u32::MAX);
        let present_bytes = hex_bytes("5d6bca56000000");
        let present = decode_server_phase_three_516_1687(&present_bytes).unwrap();
        assert_eq!(present.interface_resource_id, 0x56ca_6b5d);
        assert_eq!(
            encode_server_phase_three_516_1687(present).unwrap(),
            [0x5d, 0x6b, 0xca, 0x56, 0, 0, 0]
        );
    }

    #[test]
    fn newly_typed_decoders_reject_every_truncation_and_impossible_counts() {
        let interface = encode_interface_definition_payload(b"window-definition");
        for end in 0..interface.len() {
            assert!(decode_interface_definition(&interface[..end]).is_err());
        }

        let tick = encode_tick_interval_payload(TickInterval::duplicated(100));
        for end in 0..tick.len() {
            if end != 4 {
                assert!(decode_tick_interval(&tick[..end]).is_err());
            }
        }
        let icon = encode_icon_dimensions_payload(IconDimensions {
            width: 32,
            height: 32,
            control: IconDimensionControl(0),
        });
        for end in 0..icon.len() {
            assert!(decode_icon_dimensions(&icon[..end]).is_err());
        }

        let phase_two = hex_bytes(
            "00000100000100000000000040a100000402ea01000000436f6d6d616e647300ff9706000004020000",
        );
        for end in 0..phase_two.len() {
            assert!(decode_server_phase_two_516_1687(&phase_two[..end]).is_err());
        }
        let phase_three = encode_server_phase_three_516_1687(ServerPhaseThree5161687 {
            interface_resource_id: u32::MAX,
            world_hub: "",
        })
        .unwrap();
        for end in 0..phase_three.len() {
            assert!(decode_server_phase_three_516_1687(&phase_three[..end]).is_err());
        }

        let mut prompt = b"Title\0Default\0Help\0".to_vec();
        prompt.extend_from_slice(&0x84_u32.to_le_bytes());
        prompt.extend_from_slice(&0_u16.to_le_bytes());
        prompt.extend_from_slice(&0_u32.to_le_bytes());
        assert!(decode_server_text_prompt(&prompt).is_ok());
        for end in 0..prompt.len() {
            assert!(decode_server_text_prompt(&prompt[..end]).is_err());
        }

        let alert = hex_bytes("0700000048656c70005469746c650002004f4b0043616e63656c00");
        assert!(decode_server_alert(&alert).is_ok());
        for end in 0..alert.len() {
            assert!(decode_server_alert(&alert[..end]).is_err());
        }
        let impossible_alert = hex_bytes("070000000000ffff");
        assert!(decode_server_alert(&impossible_alert).is_err());

        let mut impossible_panels = vec![0; 26];
        impossible_panels[..2].copy_from_slice(&[0x0f, 0x01]);
        impossible_panels[13..15].copy_from_slice(&u16::MAX.to_le_bytes());
        assert!(decode_stat_panel_update(&impossible_panels).is_err());

        let impossible_rows = StatPanelUpdate {
            fixed_prefix: [0; 13],
            panels: Vec::new(),
            control: [0; 11],
            row_count: u16::MAX,
            rows: &[0, 0, 0, 0],
        };
        assert!(decode_stat_rows(&impossible_rows).is_err());
    }

    #[test]
    fn sound_play_update_and_stop_match_headless_516_1687_probe() {
        let play = hex_bytes("000000000100076b00");
        let update = hex_bytes("000000000000071a00");
        let stop = hex_bytes("ffff0000000007ff00");
        let decoded = decode_sound_command(&play).unwrap();
        assert_eq!(decoded.resource_index, 0);
        assert_eq!(decoded.flags, 0x0001_0000);
        assert_eq!(decoded.channel, 7);
        assert_eq!(decoded.volume_wire, 107);
        assert!(!decoded.is_stop());
        assert_eq!(encode_sound_command_payload(decoded), play.as_slice());
        assert_eq!(decode_sound_command(&update).unwrap().volume_wire, 26);
        assert!(decode_sound_command(&stop).unwrap().is_stop());
        assert!(decode_sound_command(&stop[..8]).is_err());

        let pan = hex_bytes("000000000000087f00014100000000000000ff");
        let frequency = hex_bytes("000000000000097f0001800000007a460000ff");
        let priority = hex_bytes("0000000000000a7f0001800000000000c800ff");
        let environment = hex_bytes("0000000000000b7f0001800000000000000005");
        let decoded_pan = decode_sound_command(&pan).unwrap();
        assert_eq!(decoded_pan.extension.unwrap().pan_wire, 0x41);
        assert_eq!(encode_sound_command_payload(decoded_pan), pan);
        assert_eq!(
            f32::from_bits(
                decode_sound_command(&frequency)
                    .unwrap()
                    .extension
                    .unwrap()
                    .frequency_bits
            ),
            16_000.0
        );
        assert_eq!(
            decode_sound_command(&priority)
                .unwrap()
                .extension
                .unwrap()
                .priority,
            200
        );
        let decoded_environment = decode_sound_command(&environment).unwrap();
        assert_eq!(decoded_environment.extension.unwrap().environment, 5);
        assert_eq!(
            encode_sound_command_payload(decoded_environment),
            environment
        );
    }

    #[test]
    fn stat_panel_envelope_tracks_panels_and_rows() {
        let one_panel = hex_bytes(
            "0f010300000000010005000000010050726f62652050616e656c00000001000000000000000002004c6162656c00065354415420616c7068610000005365636f6e6400065354415420626574610001000000",
        );
        let decoded = decode_stat_panel_update(&one_panel).unwrap();
        assert_eq!(decoded.panels, vec![b"Probe Panel".as_slice()]);
        assert_eq!(decoded.row_count, 2);
        assert!(decoded.rows.starts_with(b"Label\0\x06STAT alpha\0"));
        let rows = decode_stat_rows(&decoded).unwrap();
        assert_eq!(rows[0].row_id, 0);
        assert_eq!(rows[0].value, StatValue::Text(b"STAT alpha"));
        assert_eq!(rows[1].row_id, 1);

        let two_panels = hex_bytes(
            "0f010300000000010005000000020056616c756573204f6e650056616c7565732054776f00000001000000000000000002004e756d626572002a0000284200004e756c6c000001000000",
        );
        let decoded = decode_stat_panel_update(&two_panels).unwrap();
        assert_eq!(
            decoded.panels,
            vec![b"Values One".as_slice(), b"Values Two".as_slice()]
        );
        assert_eq!(decoded.row_count, 2);
        let rows = decode_stat_rows(&decoded).unwrap();
        assert_eq!(rows[0].value, StatValue::NumberBits(42.0_f32.to_bits()));
        assert_eq!(rows[1].value, StatValue::Null);
        assert!(decode_stat_panel_update(&two_panels[..25]).is_err());
    }

    #[test]
    fn decrypts_official_516_1687_client_phase_one_boundary() {
        let bytes = [
            0x83, 0xce, 0x00, 0x1a, 0x00, 0x33, 0xc8, 0xc8, 0xa6, 0x85, 0x4d, 0x79, 0x95, 0x61,
            0x4e, 0x3e, 0xab, 0x28, 0xa8, 0x47, 0x59, 0xb3, 0xca, 0x5e, 0x0d, 0x42, 0x43, 0xdf,
            0x59, 0x8a, 0x26, 0xbd, 0xfe, 0x80, 0xc7, 0x6c, 0x71, 0x48, 0x69, 0x5c, 0xbe, 0xbf,
            0xd5, 0xec, 0xe5, 0xa4, 0x08, 0x27, 0x46, 0xa9, 0xcb, 0x4a, 0x4a, 0x4a, 0x4a, 0x4a,
            0x87,
        ];
        let (sequence, plaintext, tail) =
            decode_encrypted_client_phase_one(&bytes, 0x5488_e1c8, 1024).unwrap();
        assert_eq!(sequence, 0x83ce);
        assert_eq!(plaintext.len(), 50);
        assert_eq!(&plaintext[..2], &[0, 0]);
        assert_eq!(&plaintext[45..], &[0; 5]);
        assert!(tail.is_empty());
        assert_eq!(
            encode_encrypted_client_frame(sequence, CLIENT_PHASE_ONE_TYPE, &plaintext, 0x5488_e1c8)
                .unwrap(),
            bytes
        );
    }

    #[test]
    fn decodes_live_desktop_phase_one_envelope() {
        let payload = hex_bytes(
            "2f000032fa0158108083b8c720fc5b0e5bbf83875ca5a600b3fbc27d7f42adcfe54a1339c3b53286a49f3dc647160000000000",
        );
        let form = decode_client_phase_one_form_516_1687(&payload).unwrap();
        let ClientPhaseOneForm5161687::NonGuest(inner) = form else {
            panic!("live desktop packet must use the non-guest form");
        };
        assert_eq!(inner.world_scoped_word, 0x7dc2_fbb3);
        assert_eq!(inner.identity_form, 0x16);
    }

    #[test]
    fn decrypts_official_516_1687_ordinary_client_frames_independently() {
        let bytes = [
            0x31, 0xb8, 0x00, 0x0b, 0x00, 0x05, 0xc8, 0xc8, 0xc8, 0xc8, 0x00, 0x1a, 0x03, 0x00,
            0x0d, 0x00, 0x03, 0x47, 0x7f, 0x7f,
        ];
        let (sequence, kind, plaintext, tail) =
            decode_encrypted_client_frame(&bytes, 0x5488_e1c8, 1024).unwrap();
        assert_eq!(sequence, 0x31b8);
        assert_eq!(kind, 0x000b);
        assert_eq!(plaintext, [0, 0, 0, 0]);

        let (sequence, kind, plaintext, tail) =
            decode_encrypted_client_frame(tail, 0x5488_e1c8, 1024).unwrap();
        assert_eq!(sequence, 0x1a03);
        assert_eq!(kind, 0x000d);
        assert_eq!(plaintext, [0x7f, 0]);
        assert!(tail.is_empty());
    }

    #[test]
    fn parses_capture_backed_initialization_packets() {
        let text = b"PROBE login\n\0";
        assert_eq!(
            decode_incoming_text(text),
            Ok(IncomingText {
                bytes: b"PROBE login\n"
            })
        );
        assert_eq!(
            encode_incoming_text_payload(IncomingText {
                bytes: b"PROBE login\n"
            })
            .unwrap(),
            text
        );

        let verb = b"\x03\0Protocol Ping\0\0\0\xff\0\x04\0";
        let decoded = decode_registered_verb(verb).unwrap();
        assert_eq!(decoded.index, 3);
        assert_eq!(decoded.name, "Protocol Ping");
        assert_eq!(decoded.metadata, b"\0\0\xff\0\x04\0");
        assert_eq!(
            decode_registered_verb_metadata(decoded.metadata),
            Ok(RegisteredVerbMetadata {
                description: "",
                category: "",
                flags_and_arguments: b"\xff\0\x04\0",
            })
        );
        assert_eq!(
            encode_registered_verb_payload(decoded.index, decoded.name, decoded.metadata).unwrap(),
            verb
        );
        let declaration = decode_registered_verb_declaration(verb).unwrap();
        assert_eq!(
            declaration.tail,
            RegisteredVerbTail::Ordinary(OrdinaryVerbTail {
                sentinel: 0xff,
                flags: 4,
                argument_count: 0,
                argument_descriptors: &[],
            })
        );
        assert_eq!(
            encode_registered_verb_declaration(declaration).unwrap(),
            verb
        );
        assert!(decode_registered_verb_declaration(b"\x01\0v\0\0\0\xff\0\x04\x01\x04").is_err());

        let categorized_bytes = hex_bytes(
            "0200566572622043617465676f72697a65640043617465676f7279206465736372697074696f6e00546f6f6c7300ff000400",
        );
        let categorized = decode_registered_verb(&categorized_bytes).unwrap();
        assert_eq!(categorized.index, 2);
        assert_eq!(categorized.name, "Verb Categorized");
        assert_eq!(
            decode_registered_verb_metadata(categorized.metadata),
            Ok(RegisteredVerbMetadata {
                description: "Category description",
                category: "Tools",
                flags_and_arguments: &[0xff, 0, 4, 0],
            })
        );
        let categorized_metadata = decode_registered_verb_metadata(categorized.metadata).unwrap();
        assert_eq!(
            decode_ordinary_verb_tail(categorized_metadata.flags_and_arguments),
            Ok(OrdinaryVerbTail {
                sentinel: 0xff,
                flags: 4,
                argument_count: 0,
                argument_descriptors: &[],
            })
        );
        assert_eq!(
            decode_ordinary_verb_tail(&hex_bytes("ff000500")),
            Ok(OrdinaryVerbTail {
                sentinel: 0xff,
                flags: 5,
                argument_count: 0,
                argument_descriptors: &[],
            })
        );
        assert!(decode_ordinary_verb_tail(&hex_bytes("ff0080840200000000")).is_err());
        assert_eq!(
            decode_instant_verb_tail(&hex_bytes("ff0080840200000000")),
            Ok(InstantVerbTail {
                sentinel: 0xff,
                extended_flags: 0x284,
                source_mode: 0,
                argument_count: 0,
            })
        );
        assert_eq!(
            encode_instant_verb_tail(InstantVerbTail {
                sentinel: 0xff,
                extended_flags: 0x284,
                source_mode: 0,
                argument_count: 0,
            })
            .unwrap(),
            hex_bytes("ff0080840200000000").as_slice()
        );
        assert_eq!(
            decode_instant_verb_tail(&hex_bytes("ff008084020000ff00"))
                .unwrap()
                .source(),
            VerbSourceMode::Negative
        );
        assert!(
            encode_instant_verb_tail(InstantVerbTail {
                sentinel: 0xff,
                extended_flags: 0x285,
                source_mode: 0,
                argument_count: 0,
            })
            .is_err()
        );
        let two_arg_bytes = hex_bytes("ff000402840000007d01880000007d01");
        let two_args = decode_ordinary_verb_tail(&two_arg_bytes).unwrap();
        assert_eq!(
            decode_fixed_verb_arguments(two_args),
            Ok(vec![
                FixedVerbArgumentDescriptor {
                    input_flags: 0x84,
                    descriptor_flags: 0x7d,
                    source_metadata: 1,
                },
                FixedVerbArgumentDescriptor {
                    input_flags: 0x88,
                    descriptor_flags: 0x7d,
                    source_metadata: 1,
                },
            ])
        );
        assert_eq!(
            encode_ordinary_verb_tail(4, &decode_fixed_verb_arguments(two_args).unwrap()).unwrap(),
            two_arg_bytes
        );
        let choice_bytes = hex_bytes("ff000401000000000040");
        let choice = decode_ordinary_verb_tail(&choice_bytes).unwrap();
        assert_eq!(
            decode_fixed_verb_arguments(choice).unwrap()[0].input_flags,
            0
        );
        assert_eq!(
            decode_fixed_verb_arguments(choice).unwrap()[0].descriptor_flags,
            0
        );
        assert_eq!(
            decode_fixed_verb_arguments(choice).unwrap()[0].source_metadata,
            0x40
        );
        let choice_descriptor = decode_fixed_verb_arguments(choice).unwrap()[0];
        assert_eq!(choice_descriptor.input_class(), VerbInputClass::ChoiceList);
        assert_eq!(
            choice_descriptor.profile(),
            VerbDescriptorProfile::ChoiceList
        );
        let descriptors = decode_fixed_verb_arguments(two_args).unwrap();
        assert!(descriptors[0].nullable());
        assert_eq!(descriptors[0].input_class(), VerbInputClass::Text);
        assert_eq!(descriptors[0].profile(), VerbDescriptorProfile::Standard);
        assert_eq!(descriptors[1].input_class(), VerbInputClass::Number);
        let popup_disabled_bytes = hex_bytes("ff004400");
        let popup_disabled = decode_ordinary_verb_tail(&popup_disabled_bytes).unwrap();
        assert!(popup_disabled.popup_disabled());
        assert_eq!(popup_disabled.source_mode(), 0);
        assert_eq!(popup_disabled.source(), VerbSourceMode::Neutral);
        assert_eq!(
            decode_ordinary_verb_tail(&hex_bytes("ff000c00"))
                .unwrap()
                .source(),
            VerbSourceMode::Negative
        );
        let scoped_bytes = hex_bytes("ff001c00");
        let scoped = decode_ordinary_verb_tail(&scoped_bytes).unwrap();
        assert_eq!(scoped.source_mode(), 1);
        assert_eq!(scoped.source(), VerbSourceMode::Positive);

        let five_verbs = hex_bytes(
            "05000000426967426164450000ffff00000070000020002000000000000246000000000001ffff000005000500040003000200010000000000000080400000",
        );
        let five = decode_appearance_icon_sections(&five_verbs).unwrap();
        assert_eq!(
            decode_appearance_verb_membership(five.core_data),
            Ok(vec![5, 4, 3, 2, 1])
        );
        let four_verbs = hex_bytes(
            "04000000426967426164450000ffff00000070000020002000000000000246000000000001ffff00000400050004000300010000000000000080400000",
        );
        let four = decode_appearance_icon_sections(&four_verbs).unwrap();
        assert_eq!(
            decode_appearance_verb_membership(four.core_data),
            Ok(vec![5, 4, 3, 1])
        );

        assert_eq!(decode_empty_initialization_payload(&[]), Ok(()));
        assert_eq!(
            decode_empty_initialization_payload(&[0]),
            Err(DecodeError::InvalidInitializationPacket)
        );

        let server_info = b"RustyDream 516.1687 Protocol Probe\0SR\0opaque";
        let decoded = decode_server_information(server_info).unwrap();
        assert_eq!(decoded.world_name, "RustyDream 516.1687 Protocol Probe");
        assert_eq!(decoded.opaque_tail, b"SR\0opaque");
        assert_eq!(
            encode_server_information_payload(decoded.world_name, decoded.opaque_tail).unwrap(),
            server_info
        );

        let repeated_instance = hex_bytes(
            "535200000000000000000000cf781e5f01000064656661756c740004020000000000000100000063326438376231316365623534343631373533663834333433313164396138300004020000",
        );
        let tail = decode_server_information_tail_516_1687(&repeated_instance).unwrap();
        assert_eq!(tail.marker, *b"SR");
        assert_eq!(tail.status, "");
        assert_eq!(tail.reserved_zeros, [0; 9]);
        assert_eq!(tail.instance_word, 0x5f1e_78cf);
        assert_eq!(tail.opaque_remainder.len(), 60);
        let remainder =
            decode_server_information_remainder_516_1687(tail.opaque_remainder).unwrap();
        assert_eq!(remainder.format, 1);
        assert_eq!(remainder.world_hub, "");
        assert_eq!(remainder.reserved_zero, 0);
        assert_eq!(remainder.interface_name, "default");
        assert_eq!(remainder.marker, [4, 2]);
        assert_eq!(remainder.reserved_zeros, [0; 6]);
        assert_eq!(remainder.opaque_word, 1);
        assert_eq!(remainder.token, "c2d87b11ceb54461753f8434311d9a80");
        assert_eq!(
            remainder.token_bytes,
            hex_bytes("c2d87b11ceb54461753f8434311d9a80").as_slice()
        );
        assert_eq!(remainder.suffix, [4, 2, 0, 0]);
        assert_eq!(
            encode_server_information_remainder_516_1687(&remainder).unwrap(),
            tail.opaque_remainder
        );
        assert_eq!(
            encode_server_information_tail_516_1687(&tail).unwrap(),
            repeated_instance
        );
        let status_tail = hex_bytes(
            "535200636f6e74726f6c6c65642d7374617475732d6d61726b6572000000000000000000caf8af3601000064656661756c740004020000000000000100000063326438376231316365623534343631373533663834333433313164396138300004020000",
        );
        let status = decode_server_information_tail_516_1687(&status_tail).unwrap();
        assert_eq!(status.status, "controlled-status-marker");
        assert_eq!(status.reserved_zeros, [0; 9]);
        assert_eq!(status.instance_word, 0x36af_f8ca);
        assert_eq!(status.opaque_remainder.len(), 60);
        assert_eq!(
            encode_server_information_tail_516_1687(&status).unwrap(),
            status_tail
        );
        assert!(decode_server_information_tail_516_1687(b"XX\0\0\0\0\0\0\0\0\0\0abcd").is_err());
        let mut uppercase_token = tail.opaque_remainder.to_vec();
        uppercase_token[24] = b'C';
        assert!(decode_server_information_remainder_516_1687(&uppercase_token).is_err());
        let mut bad_suffix = tail.opaque_remainder.to_vec();
        *bad_suffix.last_mut().unwrap() = 1;
        assert!(decode_server_information_remainder_516_1687(&bad_suffix).is_err());
    }

    #[test]
    fn incoming_text_is_bounded_binary_safe_and_exactly_terminated() {
        let payload = [0xff, b'<', 0x01, 0];
        let text = decode_incoming_text_with_limit(&payload, 3).unwrap();
        assert_eq!(text.bytes, &[0xff, b'<', 0x01]);
        assert_eq!(text.utf8(), None);
        assert!(text.contains_markup_delimiter());
        assert!(text.contains_control_bytes());
        assert_eq!(encode_incoming_text_payload(text).unwrap(), payload);

        assert!(decode_incoming_text_with_limit(b"abcd\0", 3).is_err());
        assert!(decode_incoming_text_with_limit(b"missing", 7).is_err());
        assert!(decode_incoming_text_with_limit(b"text\0suffix\0", 32).is_err());
    }

    #[test]
    fn quit_decoder_preserves_its_capture_backed_shapes() {
        assert_eq!(decode_client_quit(&[]), Ok(ClientQuit::Empty));
        assert_eq!(decode_client_quit(&[0]), Ok(ClientQuit::NullTerminated));
        assert_eq!(decode_client_quit(&[0, 0]), Ok(ClientQuit::Opaque));
        assert_eq!(decode_client_quit(&[0xff]), Ok(ClientQuit::Opaque));
    }

    #[test]
    fn topic_request_reproduces_headless_516_1687_probe() {
        let payload = b"?foo=bar\0";
        assert_eq!(
            decode_client_topic_request(payload),
            Ok(ClientTopicRequest { topic: b"?foo=bar" })
        );
        assert_eq!(
            encode_client_topic_request_payload(b"?foo=bar").unwrap(),
            payload
        );
        assert!(decode_client_topic_request(b"?foo=bar").is_err());
        assert!(decode_client_topic_request(b"?foo\0bar\0").is_err());
        assert!(encode_client_topic_request_payload(b"?foo\0bar").is_err());
    }

    #[test]
    fn nullable_text_prompt_matches_headless_516_1687_probe() {
        let payload = hex_bytes(
            "50726f6265207469746c650066616c6c6261636b0050726f62652068656c700084000000000000000000",
        );
        assert_eq!(
            decode_server_text_prompt(&payload),
            Ok(ServerTextPrompt {
                title: b"Probe title",
                default_value: b"fallback",
                help: b"Probe help",
                input_flags: 0x84,
                descriptor_flags: 0,
                prompt_id: 0,
            })
        );
        assert!(decode_server_text_prompt(&payload[..payload.len() - 1]).is_err());

        let second = hex_bytes(
            "5365636f6e64207469746c650074776f005365636f6e642068656c700084000000000001000000",
        );
        assert_eq!(decode_server_text_prompt(&second).unwrap().prompt_id, 1);
    }

    #[test]
    fn three_button_alert_matches_headless_516_1687_probe() {
        let payload = hex_bytes(
            "00000000416c6572742068656c7000416c657274207469746c65000300596573004e6f004d6179626500",
        );
        assert_eq!(
            decode_server_alert(&payload),
            Ok(ServerAlert {
                prompt_id: 0,
                help: b"Alert help",
                title: b"Alert title",
                buttons: vec![b"Yes".as_slice(), b"No".as_slice(), b"Maybe".as_slice()],
            })
        );
        assert!(decode_server_alert(&payload[..payload.len() - 1]).is_err());
    }

    #[test]
    fn rustydream_rejection_capture_actually_contains_valid_phase_one() {
        let client = hex_bytes("0001001604020000140100003273cb3e3bf8970600000000a0c0");
        let (handshake, tail) = decode_interactive_client_handshake(&client).unwrap();
        assert_eq!(handshake.extension, [0, 0, 0xa0, 0xc0]);
        assert!(tail.is_empty());
        let initial_key = recover_interactive_key(
            handshake.encryption_key_modified,
            handshake.minimum_version,
            handshake.byond_version,
        );
        assert_eq!(initial_key, 0x3fdf_7536);

        let reply = hex_bytes(
            "000100303a59dadac4d0e0e0e1eaefdafa356b303f95da0b15ec64f0b4863c56341b2585b8263fdb14f5a5b5aacdb3160929312e",
        );
        let mut runsub = RunsubState::new(initial_key, 0);
        let plaintext = runsub.decrypt_message(&reply[4..]).unwrap();
        assert!(decode_interactive_server_handshake_plaintext(&plaintext).is_ok());

        let phase = hex_bytes(
            "f83b001a0033ececca85df9827804f10e94c236b59c5caa8b1e645e8ebe14836ae1dc6d9a090bd65bd7940a439b011fd52d8f32020202020c3",
        );
        assert_eq!(phase.len(), 57);
        let (sequence, plaintext, tail) = decode_encrypted_client_phase_one(
            &phase,
            pinned_516_1687_session_key(initial_key),
            1024,
        )
        .unwrap();
        assert_eq!(sequence, 0xf83b);
        assert_eq!(plaintext.len(), 50);
        assert!(tail.is_empty());
    }
}
