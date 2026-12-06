# BYOND 516.1687 capture replay

`rustydream-conformance` provides a public, offline replay API for captured
interactive sessions. `Capture::replay_516_1687` validates the capture,
reassembles both TCP directions, derives the session key from the captured
handshake, decrypts every frame, and sends every payload through the public
protocol packet dispatcher.

Each `ReplayFrame` records its direction, client sequence (when applicable),
inner application packet ID, payload length, and one of these coverage outcomes.
When an application packet arrived through an extended-length `0x00a0`
envelope, `transport_envelope` records that outer selector independently; the
packet count and aggregate inventory therefore retain both observations.

- `Typed`: decoded by the ordinary packet API.
- `ContextRequired`: retained as a report category for older reports; all
  currently captured world packets now have bounded structural decoding.
  Stateful replay additionally validates dimensions, identifier dependencies,
  and lifecycle effects.
- `ExtendedTransport`: retained for older reports that dispatched an envelope
  without unwrapping it. Current replay unwraps `0x00a0`, verifies its RUNSUB
  checksum, and dispatches the inner selector.
- `Unknown`: an unidentified packet ID. This fails the official-corpus test.

Run the complete checked-in corpus audit without starting BYOND:

```text
cargo run -p rustydream-conformance --bin rd-corpus-audit -- captures
```

Add `--require-typed` to make contextual and extended-transport frames fail as
well. The integration suite automatically discovers every
`captures/official-516.1687-*.json` file, pins the expected corpus size so an
addition requires deliberate review, and verifies that every capture decrypts
and contains no unknown packet identifier.

Coverage gates are opt-in so ordinary replay remains useful while discovery is
in progress. `--require-observed-selectors` fails until every pinned directional
selector has retained raw evidence. `--require-no-implementation-gaps` fails
while the field inventory contains behavior-affecting uncertainty, and
`--require-complete-field-evidence` also includes evidence-only gaps. These
flags make a future “full support” claim mechanically checkable rather than an
interpretation of a successful dispatch-only audit.

The aggregate report separates three claims that must not be conflated:
successful dispatch of frames actually present in captures, observation of
each selector in the pinned 51-selector target inventory, and remaining
bounded-opaque semantic evidence gaps. Consequently an
empty per-capture `unresolved` array means only that every observed frame
dispatched; it does not claim full selector or semantic coverage. JSON output
contains `aggregate_selector_coverage`, including explicit
`unobserved_target_selectors` and `semantic_evidence_gaps` arrays.

JSON also contains `selector_coverage_matrix`, one row for every directional
inventory selector. Decoder, required server encoder, and applicable
connection-state semantics use three-valued `covered`/`not_required`/`missing`
axes. Golden-vector provenance distinguishes retained capture bytes from
static reconstruction, documented controlled/differential evidence, and
protocol-generated transport vectors. `raw_capture` is independent and is
never inferred from those constructed sources. The state axis includes
session phase/resource ordering, world map/turf mutation,
initialization barriers, UI correlations, resource-transfer state, and the
connection's retained mob/view controls; it is not limited to UI packets.
Against the current corpus the
exact raw-capture deficits are C-to-S `0x006b` and `0x0081`. Static producer
traces exist for both in the pinned desktop `byondcore.dll`, but neither is
available through an official non-GUI client component: `0x006b` is driven by
`DSStat` panel selection and `0x0081` by `DungClient::HandleLink`. An unofficial
DLL harness would not constitute an official headless capture, so these remain
explicit raw deficits. Selectors
`0x0033`/`0x0034` are backed by the retained headless client-images capture;
selectors `0x006d` and `0x00f0` are backed by the retained
headless evidence `official-516.1687-sound-animation-high-flags.evidence.json.txt`,
including exact payload bytes and executable golden tests. Selectors `0x00a7` and `0x00a8`
are now backed by the retained synthetic-client/headless-DreamDaemon capture
`headless-ui-output-516.1687/capture.headless.json.txt` and carry distinct headless-capture
provenance in the matrix.

The state axis is end-to-end rather than limited to one struct. Client phase
acknowledgements, initialization acknowledgement, resource selection, and
resource requests are phase/sequence checked by `session::ConnectionState`.
Server phase two/three, cache-finalization (`0x00cd`), bootstrap (`0x008d`),
and completion are ordered by `ConnectionProtocolState`'s initialization
tracker. Cache/resource naming dependencies are enforced by
`OutboundServerBuilder`, transfer request ordering by the server resource
serve state, and extended `0x00a0` frames inherit the inner packet's state
application after checksum-verified unwrap. The matrix marks all of these as
covered, rather than incorrectly calling them stateless.

`protocol_field_gap_summary` reports the separate 15-item field/variant audit.
Its `implementation_impact` entries identify behavior the implementation still
cannot assign or reproduce exactly. `evidence_only` means an implementation
path already exists and is tested, but the requested authoritative stock-client
or policy observation has not been retained; it must not be presented as
missing code. The current split is 11 implementation-impact items and four
evidence-only items: guest acceptance, mouse drag/drop raw evidence,
interrupted-resource client cleanup evidence, and the stock multi-client world
loop. The checked-in JSON remains the detailed source of IDs, current handling,
and the observation needed to close each item.

The 17 retained full official captures contain no `0x00a0` outer envelope:
their resource payloads fit ordinary framing. A separate sanitized headless
observation retains two exact stock-DreamDaemon outer headers for large
`0x009f` resource parts (`encoded_len` 523,797 and 195,967). Resource bodies are
omitted, while selector, length, transfer correlation, and fixture provenance
remain executable in the evidence test. The replay path also retains its
protocol-generated checksum-valid split-frame test. Consequently `0x00a0`
remains absent from the full-corpus aggregate but is no longer a raw-evidence
deficit in the selector matrix.
