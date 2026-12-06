//! Framing, encryption, handshake, and sequence primitives.

pub use crate::wire::{
    ClientHandshakeCapabilities, ClientHandshakeExtension, ClientSequenceState,
    DEFAULT_MAX_CLIENT_HANDSHAKE_EXTENSION_LEN, DEFAULT_MAX_FRAME_LEN,
    DEFAULT_MAX_HANDSHAKE_PADDING_WORDS, DecodeError, DmbExFlag, Frame, InteractiveClientHandshake,
    InteractiveServerHandshake, PermanentPortFlag, PinnedClientCompatibilityError,
    PinnedServerHandshakeCompatibilityError, RunsubState, ServerDisconnectCode,
    ServerHandshakeCapabilities5161687, add_server_key_contribution, advance_interactive_sequence,
    decode_encrypted_client_frame, decode_encrypted_client_phase_one,
    decode_encrypted_server_frame, decode_frame, decode_interactive_client_handshake,
    decode_interactive_client_handshake_with_limit, decode_interactive_server_handshake_plaintext,
    decode_interactive_server_handshake_plaintext_with_limit, decode_large_server_frame,
    decode_server_disconnect, encode_encrypted_client_frame, encode_encrypted_server_frame,
    encode_interactive_client_handshake, encode_interactive_client_handshake_with_limit,
    encode_interactive_server_handshake, encode_pinned_516_1687_server_handshake,
    encode_server_disconnect_payload, generate_server_handshake_padding,
    pinned_516_1687_session_key, recover_interactive_key, terminates_server_handshake_padding_one,
    terminates_server_handshake_padding_two,
};

/// The pre-key rejection reason observed for a handshake shorter than the
/// required baseline. This is not an encrypted disconnect code.
pub const HANDSHAKE_REJECTION_BASELINE_LENGTH: u16 = 5;
