# BYOND 516.1687 compatibility ledger

This is the implementation ledger for the only current compatibility target.
An item is complete only when it has a controlled official capture, a parser or
encoder, and a golden test. Names attached to unknown packet types are working
labels, not claims about BYOND internals.

## Transport and session

- [x] Canonical bidirectional packet dispatch: strict typed decoding for
      unambiguous packets, explicit stateful routing for atom/area families,
      separate extended-transport routing, and truly unknown packet handling
- [x] TCP envelope reconstruction in both directions
- [x] Client handshake decode, key recovery, and sequence advancement
- [x] RUNSUB encrypt/decrypt and per-frame checksum behavior
- [x] Official server-handshake decode and deterministic captured-form encoder
- [x] Ordinary encrypted CtoS/StoC frame decoding
- [x] Generate a server handshake accepted by a fresh stock client
- [x] Complete the captured probe initialization state machine after client `0x001a` through final `0x0018`
- [x] Clean quit, checksum rejection, wrong-sequence/unknown-type reset, partial-frame wait, and reconnect behavior
- [x] Idle behavior represented without inventing a timeout: no application
      keepalive or close was observed within 20 seconds, exposed as a lower bound
- [x] Fresh-handshake reconnect semantics after clean/reset/malformed sessions;
      no resumable-session token is present in the observed protocol
- [x] Extended guest identity wire grammar from the pinned serializer:
      `ff`, canonical decimal Steam account id, `@steam\0`, guest CRC, selector
      `0x1a`, exact 63..82-byte bounds, strict decoder/encoder, and malformed
      coverage. This is static-complete, not a claim of live acceptance
- [ ] Live 516.1687 guest acceptance: retain one genuine guest `0x001a` capture
      and prove DreamDaemon accepts the statically reconstructed form
      (the retained eight-case synthetic matrix is now conformance-checked and
      proves the pinned fixture rejects every guest form with reason 6 while
      accepting the non-guest control; it cannot prove guest acceptance)

## Initial packet semantics

- [x] `0x0027` incoming text
- [x] `0x0011` verb index/name, description/category boundaries, ordinary
      argument descriptors, captured instant tail, and lossless retention
- [x] empty desktop `0x000e` cache-list form
- [x] empty `0x0018` phase completion
- [x] confirmed `0x0072` world name, `SR`, ten-zero, instance-word prefix, and
      structural decomposition of its 60-byte remainder
- [x] `0x0072` instance-word provenance: exact pinned UCRT reseed/combiner trace,
      31-bit shape helper, process-instance lifetime, and startup retention
      policy (capture reproduction still requires unavailable launch-time RNG
      inputs)
- [x] Target-compatible `0x0072` 32-hex interface token. Hidden `world.hub`
      and byte-distinct custom-DMF differentials prove the hub, DMF/DMB/RSC,
      and interface resource id do not change the pinned token. Its lowercase
      encoding and constant profile are strict; only its symbolic producer
      provenance remains unknown and does not block target compatibility
- [x] `0x00fe` resource filename registration shape and round-trip codec
- [x] `0x003c` zero-based resource registration acknowledgement/selector codec
- [x] `0x0084` HTML/options/control-byte shape and round-trip codec
- [x] Phase packets `0x003b`, `0x00ef`, and client responses `0x00b7`/`0x0019` (capture-backed fields, lossless opaque acknowledgement extensions, canonical encoders, and session transitions)
- [x] Every observed login packet in the retained annotated transcript is
      routed through a typed or explicitly context-dependent decoder

## Client-visible game protocol

- [x] Multi-resource packed advertisement, request, and two-part metadata/content transfer
- [x] Large binary transfer id, indexed pulls, `0x00a0` wrapper, and chunk sizing
- [x] Large-resource gzip mode, compressed/uncompressed lengths, and CRC/ISIZE integrity
- [x] Decompressed resource-bundle entry boundaries and lossless codec
- [x] Context-bounded typed `0x009f` dispatch and encoding for every observed
      placeholder, plain metadata, compressed metadata, and content form
- [x] Context-aware `0x00a0` extended-length unwrap, RUNSUB verification, tail
      preservation, and typed inner-packet dispatch
- [x] No distinct cancellation, byte-range resume, cache invalidation, or
      resource-error reply exists in retained captures or the pinned client's
      ordinary receive switch; strict codecs reject speculative aliases
- [x] Strict `0x009f` payload classification and bounded transfer ordering/length validation
- [x] DreamDaemon binary bundle type marker, streaming content transformation,
      inverse transformation, and transformed-id derivation, verified exactly
      against retained full PNG and DMI transfers
- [x] Complete-hit versus miss acknowledgement semantics: all-hit inserts the
      exact eight-byte `0x006a` form between advertisement and `0x00cd`; miss
      omits it. Partial hits reduce to the miss path; only non-empty complete
      cache coverage emits the acknowledgement
- [x] Captured map dimensions, turf/area run streams, lifecycle batches,
      visibility indices, and incremental movement forms (unseen variants remain)
- [x] Captured appearance identity and fields: strict semantic envelope,
      ordered icon resource-table index/state, direction, layer/plane, color,
      alpha, transforms, overlays, underlays, complete optional-mask read order,
      bounded generic filter sequences, render strings, and animation
- [x] Appearance-to-resource binding differential: hidden byte-distinct AB/BA
      captures reverse compiler ids, registration order, and nonzero appearance
      indexes together; protocol and server end-to-end regressions enforce it
- [x] Captured screen objects, images, eye/view/perspective forms
- [x] Captured verb metadata, ordinary arguments, zero/text/number invocation,
      bounded multi-value arguments, and runtime membership removal/re-add
- [ ] Mouse/drag and physical key-event capture: cardinal and diagonal movement,
      registered commands, typed arguments, Topic links, and static mouse target
      shapes are implemented; retained mouse matrix contains no `0x0002` frames
- [x] Targeted text output, stat panels/rows, text and non-text prompt values,
      full snapshots, generation-gated incremental stat deltas, panel
      replacement/selection, client `0x006b` panel replies, alert dismissal,
      and correlation validation (menus remain uncaptured)
- [x] Raw-DMF skin loading, `winset`, browser install/update/close, and browser
      resource naming are typed (no captured `winget` reply or file chooser)
- [x] Sound play/update/stop, repeat, volume, centered/encoded pan,
      default/Hertz frequency, priority, environment, channel
      vacancy/collision tracking, and strict base/extended forms (unknown flag
      bits and trailing byte remain lossless; no x/y/z wire fields are proven)

## OpenDream to RustyDream execution

- [x] Pinned real OpenDream JSON schema import with lossless source retention
- [x] Type/procedure/global/resource/map and constant import
- [x] Validated first OpenDream-bytecode-to-IR lowering slice
- [x] End-to-end OpenDream JSON -> IR -> VM execution fixture
- [ ] Lower the full pinned OpenDream opcode table
- [ ] Validate control-flow targets, stack effects, and source mappings
- [ ] Lower dynamic calls, object creation/deletion, field access, lists,
      enumeration, exceptions, and host/world operations
- [ ] Reject unsupported bytecode before world startup with useful diagnostics

## VM and world semantics

- [x] Frames, arguments, locals, globals, calls, returns, and branches
- [x] Arithmetic/comparison baseline and instruction budgets
- [x] Deterministic fibers, spawn/sleep baseline, and isolated errors
- [x] Host boundary, references, ordered associative lists, and src/usr context
- [x] Atom/session state and protocol-neutral world deltas
- [ ] BYOND-accurate 32-bit number, coercion, comparison, and text behavior
- [ ] Full DM list mutation/association/copy/cut semantics
- [ ] Type tree, inheritance, proc override, `..()`, and dynamic dispatch
- [ ] Datum/atom allocation, reference lifetime, `qdel`-like deletion behavior,
      and garbage collection
- [ ] `waitfor`, exceptional control flow, recursion and scheduler edge cases
- [ ] Built-ins, regex, savefiles, filesystem, database/HTTP and native-call API
- [ ] Map initialization and world/client/mob lifecycle procs

## bworld (the world that boots the game) on the network

Work list and per-family state: `net-inventory.md`.

- [x] `world.OpenPort` / `BWORLD_PORT` start the listener; all socket work stays on the I/O threads, the world thread
      drains one event queue per tick
- [x] Stateless `0x83` query answered by `world/Topic` on the world thread (text and number results; the null result
      closes without a reply: no DreamDaemon capture of that form is retained)
- [x] Per-connection packet trace (`RUSTYDREAM_PACKET_TRACE`)
- [x] `/client` object, `client/New` and `Login` from a connect event, initialization packets from bworld's data
      (`crates/bworld/tests/net_login.rs`: the login capture replayed, 23 of 28 server packets byte-equal, `0x0072`
      equal but for the instance word, the login mob's raw flag 0x40 a known difference, the map packets `0x0008`,
      `0x0007` and the `0x006a` viewport are step 4)
- [x] Direct messages `output()` (`0x00a7`), `browse()` (`0x0084`, `null` closes), `winset()` (`0x00a8`) and `<<` text to the
      client queue; input: verbs (`0x0002`, number and text arguments), movement (`client/North()`... or the default step),
      `Topic` (`/client/Topic`) (`net_login.rs`: `output`/`winset` byte-equal to the headless `ui-output` capture, a verb's
      output and a step north observed)
- [ ] Sounds, stat panels, `browse_rsc`, prompts (`input()`/`alert()` to a client), mouse input, the default `hsrc` Topic dispatch
- [ ] Map snapshot, per-client view state, map workers (not built: needs a capture of a scripted scene and a clean-room
      ruling on the `0x0007`/`0x0008` notes; `STATUS.md` step 4). Synthetic clients measured without the map: 50 clients,
      0.26 ms of world thread per client per tick at about 40 inputs each per tick

## Verification needed before “playable prototype”

1. Stock Dream Seeker accepts RustyDream's handshake and completes initialization.
2. RustyDream sends login text and registers one verb.
3. Invoking that verb executes imported OpenDream bytecode in the VM.
4. A resource is negotiated and one icon/turf/mob is displayed.
5. Movement input updates the mob for two simultaneous clients.

## Protocol-only completion audit

The machine-readable target inventory currently contains 51 directional outer
selectors: 14 C-to-S and 37 S-to-C. Of these, 50 have typed grammars and
`0x00a0` is a typed transport envelope. The exact-width `0x000b` and `0x000d`
profiles are structurally complete: pinned receiver data flow proves that
packet presence advances readiness without reading their profile bytes. Every
retained official frame reaches a typed or explicitly context-dependent decoder, and
every production dispatch arm is guarded by inventory drift tests.

The SS13-ready blocker ledger is narrower than universal BYOND compatibility.
The real RustyDream TCP loop now has an executable GUI-free test in which two
clients initialize concurrently, receive identical independent world/resource
state (including map, appearance, image/screen membership, stat, browser,
targeted output, winset, and sound packets), submit Topic and movement, download
the resource independently, close, and a fresh connection invokes a verb and
repeats the resource flow. The Topic path returns output only to its originating
connection, and the resource client accepts legal interleaving of active events
with transfer replies. That test also fixed the server's
`0x0018`/resource-readiness ordering deadlock.

The movement leg also drives a post-bootstrap production batch through the
stateful outbound encoder: stat full refresh plus incremental delta, browser
update/close, sound update/stop, animation, map detach/container reinsertion,
and lifecycle removal/reference reuse. The other concurrent client does not
observe those events, and a reconnect receives only a fresh initial snapshot.
Client-originated production routing is exercised with text, number, and
multi-value registered verbs; one-target click and two-target drag envelopes;
stat-panel selection; prompt replies; and alert replies. Each produces a
connection-local semantic acknowledgment. A malformed typed-value command is
rejected without preventing a fresh client from initializing and invoking a
valid command afterward.

TCP robustness is exercised on the actual server with a deliberately split
encrypted frame and with an active input plus initial resource request combined
into one write. Wrong sequence, corrupt checksum, malformed UI, and malformed
resource clients run beside a healthy transferring client; every invalid socket
is rejected independently while the healthy resource and semantic input flow
completes unchanged.

A bounded churn test adds fifteen simultaneous first-wave connections mixing
unique Topics, movement/world transitions, typed verbs, wrong-sequence and
checksum failures, malformed resource traffic, and metadata-only interrupted
downloads. Unique Topic bytes never appear on another socket. Eight concurrent
fresh reconnects then repeat initialization and byte-exact resource delivery,
guarding session/sequence/resource cleanup without a long-running soak.

The live table also exposes a deterministic multi-part compiler-backed resource
beside the small plain fixture. Concurrent clients download distinct resources
while movement, Topic, and verb actions are inserted between indexed part
pulls. A client disconnects after part one; a fresh connection receives the
same stable transfer id, restarts at metadata/part one, and reconstructs bytes
identical to the uninterrupted transfer. Compression is cached world-wide so
concurrent clients do not repeatedly block the async server on identical work.

Production teardown is covered at phase-one, phase-two, initialization-signal,
resource-readiness, metadata, and multipart-content checkpoints using explicit
TCP write-half-close, plus the checksum-reset path. Per-server task metrics
prove every accepted connection task completes before six simultaneous fresh
reconnects begin and again after they finish. A healthy concurrent Topic and
resource client remains byte-exact throughout the teardown wave.

Slow-client resilience uses a three-second operational *frame progress* bound:
initial handshake/initialization reads, the remainder of a frame after its first
byte, and outbound writes must progress. Waiting for the first byte of a new
active-session frame remains unbounded, so this is explicitly not an invented
BYOND idle timeout. Partial handshake, encrypted-header, encrypted-body, and
three multipart clients that stop reading part one are held beside a healthy
large transfer; all seven tasks terminate and the healthy bytes remain intact.

A deterministic mutation matrix covers every production C-to-S selector using
canonical payload shapes with bounded truncation, count, terminator, checksum,
or sequence changes. Active-only malformed packets are checked against the
documented disconnect-versus-silent-reset policy; truncated phase one and a
wrong phase-two selector exercise initialization rejection. Opaque mutated
view/input/ack bodies remain intentionally tolerated and still reach exact
resource bytes. Concurrent healthy clients and task counters guard against
panic, leaked tasks, and cross-session state contamination.

The protocol-only deterministic property suite enumerates all 51 directional
selectors from the machine-readable inventory. Empty, truncated, all-zero,
all-one, hostile u16/u32 count prefixes, selector-pattern, and 257-byte boundary
payloads must return a bounded result without panicking; every successful typed
decode is canonical under decode/encode/decode/encode, while unknown selectors
retain exact bytes. Transport cases cover every truncation of encrypted frames,
coalesced tails, and sequence values around `0xffff`/`0x0000`. Failed protected
stateful encoding is verified not to commit resource registration state.

There are no remaining known SS13 wire/runtime parser blockers. The canonical
`0x0007` implementation uses the receiver's shared prefix and ten counted
sections instead of the earlier structurally contradicted 95/105-byte scalar
projections. Generic reference and choice values have lossless wire handling,
automatic client-CID namespace mirroring, live action resolution, and explicit
caller-owned DM-class authorization. All ten
`0x0008` lifecycle sections now have a canonical context-aware mixed-packet
decoder, encoder, and transactional state path, including their revision gates
and nested particle properties. Authenticated
identity proof integration is an account/security authenticity extension, and
idle deadlines are server operational policy; neither is required to frame
and run the ordinary SS13 traffic tier. The private identity algorithm is now
tracked as an optional external-authenticity extension rather than a protocol
field blocker. Mouse/drag capture is evidence-only because its static
grammar and lossless fallback are implemented. A generic physical key packet is no
longer listed: static producer analysis disproves an outer-selector path and
shows only the implemented `0x0002` movement macro pulses. Guest acceptance and
native file prompt/upload are optional compatibility extensions, not SS13-ready
blockers. Filter IDs `1..14`, infinity/NaN producer behavior, flag clamping,
resource interruption cleanup, and full restart from part one are now backed
by retained headless differentials.

The `0x0072` token/resource-id generators, authentication meaning of the 23-byte
prefix plus post-token/trailer bytes in `0x001a` remain deliberately
unresolved. The idle API retains the observed 300-second lower bound and
deliberately returns no protocol-layer deadline; offline socket-loop analysis
classifies any configured inactivity deadline as host policy rather than a
missing wire behavior. Controlled phase-word overrides rule out a required
instance-word/resource-selector match on the tested unauthenticated path. The
phase-one prefix's first-NUL field
boundary and selectors `0x16`/`0x1a` are typed; no account meaning is inferred.
These gaps do not block lossless transport, but they do block claiming full
semantic equivalence.
