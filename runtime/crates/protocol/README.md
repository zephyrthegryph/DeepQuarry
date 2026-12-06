# rustydream-protocol

Network framing and typed wire messages for the BYOND 516.1687 compatibility
target.

Implemented and capture-tested here are the stateless `0x83` `world.Topic()`
protocol, the interactive Dream Seeker handshake, RUNSUB encryption and
checksums, client sequence advancement, generic encrypted frames, the observed
login-phase state machine, incoming text and verb registration, and the known
resource request/reply forms.

This crate intentionally distinguishes verified fields from opaque bytes. A
packet is not given semantic field names merely because RustyDream can replay
it. Current evidence, packet transcripts, and the remaining unknowns are kept
in `../../docs/protocol.md`, `../../docs/packet-catalog-516.1687.md`,
`../../docs/client-packets-516.1687.md`,
`../../docs/static-client-recon-516.1687.md`,
`../../docs/map-appearance-516.1687.md`, and `../../docs/compatibility-516.1687.md`.

Scope is deliberately pinned to BYOND 516.1687. Supporting another version
requires its own controlled captures and golden vectors rather than widening
the existing decoders heuristically.

## Public API

The crate intentionally has no flat compatibility API. Consumers select a
protocol domain explicitly:

- `codec`: checked `WireReader`/`WireWriter` plus `WireDecode`/`WireEncode`
- `transport`: framing, handshake, RUNSUB, checksums, and sequences
- `packet`: decrypted typed dispatch and packet identifiers
- `session`: I/O-free connection phase and resource-selection state
- `initialization`: login and bootstrap messages
- `resources`: advertisement, bundle, metadata, and chunk codecs
- `world`: map, atom, appearance, screen, image, and animation messages
- `ui`: browser, output, prompts, stats, and sound
- `query`: stateless public `0x83` Topic queries

```rust
use rustydream_protocol::{
    resources::ResourceRequest,
    session::{ConnectionState, InboundPacket, SessionAction},
};

let mut session = ConnectionState::new(0x83ce, 2);
let action = session.accept_packet(InboundPacket {
    sequence: 0x83ce,
    kind: 0x001a,
    payload: &[0; 50],
})?;
assert!(matches!(action, SessionAction::ClientPhaseOne { .. }));

let _request_type: Option<ResourceRequest> = None;
# Ok::<(), Box<dyn std::error::Error>>(())
```

Packet implementations should use the checked codec helpers instead of manual
slice indexing. Conditional or partly opaque formats remain explicit rather
than being hidden behind generic serialization derives.
