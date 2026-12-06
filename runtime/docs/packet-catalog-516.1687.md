# BYOND 516.1687 packet catalog

## Dispatch inventory

`protocol::inventory::OUTER_SELECTOR_INVENTORY_516_1687` is the canonical,
machine-readable comparison between the pinned outer receive switches and the
production `ClientPacket`/`ServerPacket` APIs. It records direction, selector,
name, and whether the grammar is typed, bounded opaque, or a transport
envelope. Tests enforce sorted uniqueness and ensure every production dispatch
arm occurs in the inventory.

Every typed server-to-client selector in that inventory is encoded through
`ServerPacket::encode_payload`. The outbound builder rejects wrapping a known
selector in the raw `Unknown` variant, so typed validation cannot be bypassed;
genuinely unknown selector numbers remain lossless. `0x00a0` is the explicit
transport-envelope exception. Production resource metadata/content (including
large wrapped chunks) and final initialization packets use this same typed
boundary.

The pinned DreamDaemon queue-message table at `0x102ab63f` is deliberately a
second inventory, `INTERNAL_QUEUE_SELECTORS_516_1687`. Its selectors are
`00,2b,42,43,4b,52,53,58,5f,7b,88,94,95,a2,a4,bf,c0,d9,db,ec` and are not
outer C-to-S packet types. In particular, promoting `0x0042` mouse queue class
or its neighbors into `ClientPacket` would be a layer error. The outer
selectors recovered for the target are all represented in the public API; the
remaining gaps are semantic fields within bounded entries, including the exact
opaque fields listed in the compatibility audit, not an unrepresented packet
family. The initialization signals `0x000b`, `0x000d`, `0x0019`, and `0x00b7`
are structurally complete even though the first two retain unnamed values and
the latter two carry receiver-ignored extensions. Selectors accepted only by a fallback, or known
solely from historical WebClient versions, are not presented as target
families.

This is the working inventory for RustyDream's single compatibility target.
"Typed" means the implemented codec has capture-backed field boundaries; it
does not imply that every retained opaque field is understood. Packet names
without confirmed semantics are deliberately descriptive rather than claims
about BYOND internals.

Primary evidence is the controlled corpus in `captures/`, the fixture worlds in
`fixtures/byond-516/`, and the public reverse-engineering notes in
[`byond-data-docs`](https://github.com/20kdc/byond-data-docs/blob/master/protocol/Protocol.md).

## Client to server

| Type | Phase / working name | Status | Remaining work |
|---:|---|---|---|
| `0x0000` C→S | Quit | Typed | Empty payload receives clean server disconnect. |
| `0x0000` S→C | Disconnect/rejection | Typed | Exact `reason:u16le`; target meanings are clean `0`, rejected packet `2`, invalid initialization `6`, and invalid checksum `11`. Every client branch is terminal; unknown codes round-trip losslessly. |
| `0x0000` S→C pre-key | Handshake rejection | Typed | Distinct exact `reason:u16le | minimum-version:u32le` form; baseline-too-short is reason `5`, minimum `490`. Unknown reasons round-trip and the client closes. |
| `0x0001` | Interactive handshake | Typed 18-byte baseline, 516 capability-word/trailing extension view, bounded exact encoder, tolerant target validator, exact captured-profile validator, and bit-difference diagnostics | Individual meanings of the exact `0xc0a00000` target bits remain unknown. |
| `0x0002` | Command event / invoke verb | Cardinal/diagonal movement and registered multi-value arguments typed; tag-3 kind1/kind2 values resolve through their CID tables, while evidence-backed mouse-header kind1 resolves separately through the appearance-assignment table; exact one-target, two-target, and wheel tail layouts plus target promotion are exposed | Map remaining mouse-header kinds without aliasing their numeric values to tag-3 namespaces; retain passive physical-event frames for conformance. |
| `0x000b` | World-ready response | Strict four-byte codec; all-zero pinned readiness profile, lossless unknown values, tolerant initialization-state retention | Individual bits/words are not read on the proven receiver phase path. |
| `0x000d` | Initialization profile (legacy input/view-state label) | Strict opaque two-byte codec; pinned `7f 00` profile, lossless unknown values, tolerant initialization-state retention and exact-width typed projection | Individual bit meanings remain unknown; receiver data flow does not treat it as movement or live key state. |
| `0x0019` | Initialization response | Canonical empty or bounded lossless ignored extension; typed session transition | Receiver consumes no extension fields before advancing phase. |
| `0x001a` | First encrypted phase | Exact non-guest 50-byte owned round trip plus statically complete guest form: `ff`, canonical decimal `u64`, `@steam\0`, guest CRC, selector `0x1a`, exact 63..82-byte bounds, strict encoding and malformed coverage | Retain a genuine guest capture and prove live DreamDaemon acceptance; identity/authentication meaning of opaque common fields remains unknown. |
| `0x003c` | Resource registration acknowledgement/selector | Typed | Strict `registration-index:u32le`; indices zero then one select the corresponding `0x00fe` resources. |
| `0x0081` | Browser Topic | Typed | Additional Topic strings and reference-bearing links. |
| `0x009f` | Resource request | Typed strict observed form plus per-connection serving state | Latest `0x003c` registration binding, advertised-id metadata restart, transfer-id content pulls, invariant sentinel/reserved fields, strict increasing part index, and duplicate/stale/out-of-order rejection. No range/cancel/resume form is evidenced. |
| `0x00b7` | Phase-two acknowledgement | Canonical empty or bounded lossless ignored extension; typed session transition | Receiver consumes no extension fields before advancing phase. |
| `0x0062` | Prompt reply | Shared five-tag typed values, strict encoding, and correlation id | A distinct cancellation sentinel is not evidenced. |
| `0x006b` | Stat panel selection | Static generator-proven `panel-index:u16le | generation:u8 | panel-name:NUL`, typed and encodable; index, generation, and name are transactionally checked against the latest server stat state | Native client behavior after a server rejects a stale selection. |
| `0x0092` | Alert reply | Correlated button selection and empty dismiss/close sentinel | Native-close versus programmatic-cancel distinction. |

## Server to client

| Type | Phase / working name | Status | Remaining work |
|---:|---|---|---|
| `0x0001` | Interactive handshake | Typed Boolean permanent-port/DMB-EX flags, version-gated extended-ID capability bit, normal-width target validator, predicate-terminated bounded padding generator/parser, and exact encoder | Seven retained capability bits and the padding entropy distribution remain unknown; alternate-width packet bodies are deliberately rejected. |
| `0x0007` | Map initialization/world update | Typed initialization, appearance, horizontal/vertical spatial, spatial-plus-appearance, exact detach/reinsertion, visibility add/remove, and mob/NPC lifecycle forms; replica checks and transactional state | The retained headless matrix proves that NPC lifecycle records reuse the `0x0008` record grammar under this selector. Unobserved flag/count combinations and the detailed 105-byte reinsertion fields remain opaque. |
| `0x0008` | Atom lifecycle/appearance update | Six capture-backed complete layouts; bounded/lossless creation, removal, appearance, spatial, direction, and combined codecs with transactional reference/slot/coordinate/appearance state | The same record grammar is also emitted under `0x0007` for NPCs; the selector is therefore not itself a complete atom-class discriminator. Uncaptured combinations remain opaque. |
| `0x0009` | Client atom-table appearance assignment | Static receiver-proven target index, low-16-bit effective appearance ID, ignored-but-lossless reserved byte, canonical encoder, and transactional per-target state | Complete for the pinned receiver path; index zero is the retained client-mob case. |
| `0x000e` | Cache list | Empty, one-entry, and packed multi-entry forms typed; pinned handler exhaustively parses fixed five-byte records | No deletion/invalidation subform exists in the pinned ordinary receive handler. |
| `0x0011` | Register verb | Strict declaration codec for names, popup/hidden/source flags, ordinary `u32` input descriptors, and extended instant tail | Exact DM labels for signed source modes and uncaptured descriptor metadata values. |
| `0x0018` | Initialization completion | Typed empty form | Non-empty variants and reconnect behavior. |
| `0x0020` | Area stream | Captured run/instance forms typed | Complex area instance batching. |
| `0x0026` | Appearance description | Strict semantic envelope and bounded core/optional/filter parsing; byte-distinct hidden AB/BA captures prove compiler ids, registration order, and nonzero appearance resource indexes reverse together, with protocol and server E2E regressions | Capture uncommon parameter values; all statically discovered mask branches already have lossless framing. |
| `0x0027` | Incoming text | Typed, bounded raw C string | Receiver consumes exactly one NUL-terminated byte string and sends it to the default output target. Bytes are not UTF-8-validated; markup/control interpretation is downstream. No receiver-local suffix exists. |
| `0x0037` | Tick intervals | Typed 4/8-byte base and optional runtime millisecond intervals; zero runtime falls back to base | Server-side condition that chooses a divergent runtime interval. |
| `0x0033`/`0x0034` | Client image add/remove | Exact 15-byte add and four-byte remove forms; Object/Mob are strict implicit-zero locations, Turf is a bounded linear index, unknown selectors remain lossless, and ownership is tracked transactionally | Nonzero Object/Mob values are rejected because no receiver-supported meaning was found. |
| `0x0038` | View-center appearance | Typed 4/12-byte forms: appearance reference and optional four signed pixel-bound adjustments | Exact public names/order of the four bound edges. |
| `0x003b` | Initialization phase two | Custom-input/Click/authentication-disabled flag differentials, icon-resource flag, initialization-resource count, fixed `Commands\0` category, and lossless encoding | Remaining fixed fields and other flag meanings. |
| `0x003e` | View layout | Typed 12-word layout with per-axis world size, outer/padded spans, core view size, leading/trailing overscan, receiver-proven padded center, strict span relations, lossless asymmetric state, revision/delta tracking, and transactional correlation with the current `0x006a` turf index | Exact engine role of the outer span beyond its observed `padded + 8` reservation; eye/perspective remain outside this packet. |
| `0x0061` | Turf run stream | Typed captured run grammar | Larger mixed maps and uncommon run opcodes. |
| `0x0062` | Input prompt | Typed full input-class mask, external-choice descriptor, prompt id, and class-aware reply correlation | Exact shared-value tag split for file/icon/sound/reference results. |
| `0x006d` | Sound command | Typed play/update/stop; composable repeat `0x00010000` and wait `0x01000000`; 9-byte base, 19-byte properties (`pan`, frequency, priority byte, composable status byte, environment), and 26-byte spatial (`x/y/z/falloff` floats) families. Official differentials map MUTE/PAUSED/STREAM/UPDATE to status bits 1/2/4/16 and prove falloff values 0.25/1/2.5 | Reserved base flag bits without a pinned DM producer; STREAM backend behavior and channel collision policy. |
| `0x006a` | Visibility/location/stat update | Selectors 00/04/06/08/09/0f typed and encodable; composite `06 01` refresh panel replacement/selection/addition/deletion order is fully decoded and generation-gated; malformed known prefixes strict; unknown selectors lossless | Eye/perspective changes have no separately evidenced `0x006a` field. |
| `0x0071` | Client mob reference | Typed `reference:u32le` form with encoder; receiver updates the player Cid and invalidates view state | Null/sentinel behavior beyond captured zero. |
| `0x0072` | Server information | Complete nested target validator for world name, `SR`, status, nine-zero region, process-scoped 31-bit instance word, explicit caller-supplied `world.hub`, interface name, lowercase 32-hex token, and suffix; hidden official alpha/beta hub differentials prove hub and token independence | Recover the default/custom interface-token generator and name remaining fixed fields. Send-time derivation from `world.hub` is experimentally ruled out. |
| `0x0076` | `client.screen` membership | Exhaustive pinned operation switch: add `2` and remove `1`; typed cumulative batches, fixed `00 01 00` removal trailer, ownership validation, encoding, and transactional state | Trailer subdivision remains unproven; complex `screen_loc` stays lossless text. |
| `0x0084` | Browser content | Typed install/update, empty-HTML close, invalid non-empty close, options, and transactional state with canonical encoders | No receiver branch or fixture establishing meanings for operation values above one. |
| `0x008d` | Initialization bootstrap barrier | Typed empty shape, canonical encoder, strict transition after cache finalization | Narrower internal engine side effects. |
| `0x0092` | Alert prompt | Strict 0-3 button forms, trailing-empty trimming, stock `OK` fallback/default, and correlated selection/empty close | Native-close versus programmatic-cancel cause is not distinguishable. |
| `0x009f` | Resource metadata/content | Typed strict plain/compressed metadata and ordered content chunks | Resume, cancellation, and server-error messages are absent from retained evidence; strict codecs do not alias reserved fields. |
| `0x00a7` | Targeted output | Exact two-field grammar; text/legacy-byte value view, default/control/property destinations, bounded encoder and per-client latest-value state | Receiver exposes no packet-level typed-value tag; non-text DM values are formatted before emission. |
| `0x00a8` | Winset command | Quoted/escaped multi-assignment parser, outer and qualified control selectors, empty reset values, transactional state, bounded codec | Unknown property names remain byte-preserving and receiver-defined. |
| `0x00af` | Interface/skin definition | Typed default/text/legacy-byte DMF plus fixed four-zero trailer, configurable limits, lossless encoder | No separate binary discriminator found in pinned receiver. |
| `0x00c8` | World icon dimensions | Typed independent width/height, zero-to-32 normalization, native-icon enabled/disabled bit, checked mode construction, height-stride mode 0, distinct width-stride modes 1/2, and lossless unknown modes | Low-mode engine purpose beyond their proven stride/extent behavior. |
| `0x00cd` | Cache-finalization barrier | Typed empty shape, canonical encoder, strict transition after phase three/cache advertisements | Narrower internal engine side effects. |
| `0x00ef` | Interface resource selection | Typed resource id/sentinel, repeated `world.hub:NUL`, and fixed two-zero trailer; official byte-distinct DMF differential proves compiler resource-id correlation | Version variants. |
| `0x00f0` | Appearance/filter animation | Start/completion/parallel continuation typed and encoded; all target DM easing modes plus EASE_IN/EASE_OUT and the target low-byte END_NOW, LINEAR_TRANSFORM, PARALLEL, SLICE, and END_LOOP flags named; per-reference sequence/chain/interruption tracker | High unproven wire flag bits remain lossless; target RELATIVE/CONTINUE flags do not fit the observed one-byte field and have no proven wire location. |
| `0x00fe` | Browser resource name | Typed repeated `registration-index:u32le | filename:NUL` records; AB/BA resources prove zero-based registration order and client `0x003c` selects the same index | No deletion/invalidation branch exists in the pinned receiver; resource identity generation remains separate. |

## Coverage rule

A row is considered fully understood only after it has:

1. At least two controlled observations that vary one relevant input.
2. A bounded decoder that rejects malformed/truncated data.
3. An encoder where the server needs to emit the packet.
4. Golden vectors from official 516.1687 traffic.
5. A live or synthetic state-machine test proving ordering and direction.

Unknown packet types and unverified tails remain losslessly opaque so later
captures can refine them without breaking the wire model.

`rd-corpus-audit <capture-or-directory> --json` emits the same audit as a
machine-readable array. Each capture object reports total frames, distinct
packet families, stateful semantic/context/rejection counts, and an unresolved
list containing direction, numeric packet type, payload length, dispatch class,
and any stateful error. CI can add `--require-typed` to make contextual,
extended, or unknown frames fail the command; without it, only truly unknown
dispatch fails. This report is the reproducible coverage summary behind this
catalog rather than a manually maintained packet-count claim.

## Prioritized remaining experiment matrix

| Priority | Area | Minimal controlled differential | Completion evidence |
|---:|---|---|---|
| P0 | Client input | One physical key, mouse, and drag event per fixture | Diagonal movement and command framing are implemented; retained mouse matrix contains no command frames |
| Complete | Verb/prompt/mouse generic values | Receive reference and choice-bearing actions | All five shared tags are retained for server policy; live table-A/table-B references resolve transactionally, explicit registry/class policy authorizes references, and text/alternate-text/null choice projections are typed. Native choice-widget provenance is optional evidence. |
| P1 | Visibility | Independent eye, z, perspective, and non-square view changes | Semantic names for all `0x006a`/`0x003e` words |
| P1 | Appearance values | One uncommon property/filter mutation at a time | Mask/filter framing is complete; semantic names and value constraints remain |
| P1 | Lifecycle | Mixed atom classes and multi-client visibility | Creation/bootstrap/removal ownership, transactional failure, and reference reuse are implemented; uncommon record classes remain |
| P1 | Resources | Retain a client-side mid-content interruption capture | Static dispatch closes invalidation/deletion as `0x000e`/`0x00fe` subforms and finds no ordinary cancel/range/error selector; retry evidence and strict bounded tracking implement interruption plus full metadata restart without byte-range resume. |
| P2 | UI | `winget`, menus, file chooser, and explicit prompt cancellation | Non-text prompt values, browser close/update, output, and stat rows are implemented |
| P2 | Sound | Environment, offsets, frequency, repeat, and channel collision | Complete optional flag/field layout |
| P2 | Session | Genuine guest login/acceptance, authenticated identity differentials, and a longer idle observation | Guest wire grammar is static-complete; state transitions and bounded failure responses are implemented |

P0 experiments gate a minimally interactive compatible client. P1 gates
general world rendering/state correctness. P2 covers broader Dream Seeker
features after the main world loop is usable.
