# BYOND protocol research notebook

This is a clean-room interoperability notebook. It records public documentation,
publicly posted examples, and observations produced with software we are allowed
to run. It does not contain decompiled BYOND code.

## Keep the two protocols separate

DreamDaemon's TCP port accepts more than one kind of connection:

1. **Stateless Topic/export queries.** External tools open a TCP connection,
   submit one `world.Topic()` request (commonly `?status` or built-in `ping`),
   receive a scalar reply, and close. This is the widely implemented `0x83`
   protocol. Supporting it is useful for health checks and server browsers, but
   does **not** let Dream Seeker enter a world.
2. **Interactive Dream Seeker sessions.** These negotiate a persistent player
   connection and carry authentication, resources, commands, appearances, map
   state, UI operations, sound, and more. Public information is fragmentary and
   version-sensitive. No handshake is claimed as understood yet.

DM's official guide documents the *semantic* `world.Topic(Topic, Addr, Master)`
and `world.Export()` interface, including `ip:port#topic` and the built-in
`ping`, whose result is one plus the player count. It does not specify bytes on
the wire.

## Confirmed community `0x83` request layout

Multiple independently published query clients use this byte sequence:

```text
00 83 LL LL  00 00 00 00 00  <topic bytes> 00
|  |  |       reserved         usually begins ?  NUL
|  |  big-endian payload length (5 + topic length + 1)
|  packet id
frame prefix
```

The two-byte length counts everything after the four-byte header. A published
PHP example expresses it as `00 83`, `pack("n", strlen(topic)+6)`, five zero
bytes, topic, zero. The Python example linked below independently uses
`struct.pack('>xcH5x', ...)`.

Observed response framing is also `00 83 LL LL`, followed by a typed scalar:

- `06`, text bytes, usually a trailing NUL;
- `2a`, four bytes representing a BYOND 32-bit number (community clients treat
  it as a little-endian IEEE-754 float).

Unknown tags must remain opaque. A decoder must apply a size limit before
allocating or waiting for attacker-controlled payload lengths. The protocol
crate defaults to 64 KiB and permits callers to choose a smaller cap.

## Experimental modern CtoS handshake parser

The user supplied the incomplete reverse-engineering notes in
[`20kdc/byond-data-docs/protocol/Protocol.md`](https://github.com/20kdc/byond-data-docs/blob/master/protocol/Protocol.md).
Based narrowly on that source plus a local capture, `rustydream-protocol` can
recognize and parse a modern client-to-server `0x0001` handshake:

```text
type:u16be = 0001 | length:u16be | payload (at least 18 bytes)

payload:
  byond_version:u32le
  minimum_version:u32le
  encryption_key_modified:u32le
  first_sequence:u16le
  byond_minor_version:u32le
  remaining bytes retained as an opaque extension
```

The cited notes say the last named field was absent in version 354 but do not
identify exactly when it appeared. More importantly, a local loopback capture
from BYOND 516.1687 connecting to `byond://127.0.0.1:17778` began:

```text
0001001604020000140100003a76914a8adb97060000000000a0c0
```

Here `0x0016` declares a 22-byte payload: the documented 18-byte prefix followed
by the four unknown bytes `00 00 a0 c0`; there is no trailing byte. The parser
therefore requires the known prefix and retains any declared extension rather
than pretending it understands or rejecting it. This single Windows 516.1687
observation must not be generalized to every 516 build or platform.

For subsequent non-handshake CtoS frames, the cited source documents a
big-endian 16-bit sequence prefix. Starting from `first_sequence`, advance it
with wrapping 32-bit arithmetic:

```text
x = u32(sequence) * 0x43d4
x = x + (x / 0xfff1) * 15
sequence = low_u16(x)
if sequence == 0: sequence = 1
```

The crate exposes this advancement independently; it does not yet parse
post-handshake frames.

### Publicly documented key and RUNSUB primitives

The supplied notes state this exact relation for the client handshake field:

```text
encryption_key_modified = encryption_key
  - ((minimum_version * 0x10000) + byond_version)   (mod 2^32)
```

The initial key can therefore be recovered with the inverse wrapping addition.
The server handshake later contains a 32-bit contribution which is added to
that key, also modulo 2^32. The crate implements both arithmetic operations.

The linked public [`RUNSUB.md`](https://github.com/20kdc/byond-data-docs/blob/master/algorithms/RUNSUB.md)
describes two pieces of state: a 32-bit key and an 8-bit wrapping checksum of
plaintext. For each plaintext byte, encryption adds:

```text
checksum + (key >> (checksum % 32))
```

to that byte with 8-bit wrapping, then adds the plaintext byte to the checksum.
The resulting checksum is appended to the message without encryption.
Decryption performs wrapping subtraction and verifies the appended checksum.
`RunsubState` implements this transformation while requiring callers to supply
the initial state; the protocol state machine and initial checksum remain open.

The crate also implements the two published predicates for detecting the final
32-bit word in each server-handshake padding run. This does **not** tell us how
many padding words a conforming server should generate, their distribution, or
the exact encryption/framing boundary.

### Confirmed 516.1687 server-handshake encryption boundary

The clean-room login capture in `captures/official-516.1687-login.json` contains
this first official server write:

```text
0001 0030 | 47 encrypted bytes | 2e
 type len                         checksum
```

For this pinned build, the four-byte type/length header is plaintext and the
declared 48-byte payload consists of 47 RUNSUB ciphertext bytes followed by the
unencrypted checksum. Recovering the key from the client's preceding handshake
produces `0x2da24c12`. RUNSUB decryption with that key and an initial checksum of
zero yields a 47-byte plaintext whose wrapping sum is `0x2e`, exactly matching
the final wire byte.

The decoded prefix is:

```text
byond_version       516
minimum_version     490
is_permanent_port   1
dmb_flags_has_ex    1
unknown             1
```

Three first-padding words follow; the third satisfies the first documented
terminator predicate. The next word is key contribution `0x26e695b6`. Five
second-padding words follow; the fifth satisfies the second predicate and ends
the plaintext exactly. The resulting post-handshake key is `0x5488e1c8`.

This directly contradicts the older public note that the server handshake has
60 content bytes: the observed 516.1687 frame declares 48. The protocol parser
therefore uses the padding terminators and exact exhaustion rather than a fixed
historical size.

The immediately following client write confirms that sequence, type, and length
are outside RUNSUB: it begins `83ce 001a 0033`, where `83ce` is the first
sequence from the client handshake. The 51 declared bytes contain 50 bytes of
ciphertext followed by checksum `87`. Decrypting with the updated key and
checksum zero produces a wrapping plaintext sum of `87`.

Every later frame tested in this capture resets checksum state to zero. The
server's `0x003b`, `0x00ef`, `0x000e`, `0x006a`, and `0x00cd` frames each
decrypt and validate independently. So do the client's later `0x00b7`,
`0x000b`, `0x000d`, and `0x0019` frames. Both directions use the same updated
key, while neither carries checksum state across frames. All observed encrypted
frames, including client `0x001a`, include the checksum in their declared
length. The protocol crate has capture-driven directional decoders and a typed
phase-one entry point.

The server-handshake encoder is now reproducible when the caller supplies both
padding word runs. It validates that only the final word of each run satisfies
the appropriate terminator, serializes the fields little-endian, encrypts with
checksum zero, and counts the checksum in the payload length. It reproduces the
official captured frame byte-for-byte when given its captured words. A bounded
candidate-word helper now stops at the first terminator and fails if no
terminator occurs within the caller's limit; it deliberately accepts entropy
from the caller because static receiver analysis does not prove that the client
requires a particular random distribution.

Pinned Dream Seeker reads the third flag byte only for server versions at least
433 (`0x1b1`). At `0x1003b51d..0x1003b52f` it tests bit `0x02`, stores that bit
as a boolean, and clears it from the retained flag byte. The boolean is then
passed throughout map/appearance readers which choose alternate ID widths.
The protocol API therefore exposes bit 1 as `uses_extended_ids` and preserves
the other seven bits without speculative names. Every retained 516.1687 server
handshake has raw value `1`, so extended IDs are off and bit 0 remains unknown.

The same receiver loop at `0x1003b534..0x1003b594` proves both padding runs are
nonempty, consist of complete little-endian words, and end at the first word
satisfying their respective masks. It contains no intrinsic word-count bound;
the enclosing framed buffer supplies exhaustion. RustyDream retains its
explicit conservative bound to prevent hostile unbounded scans.

### RustyDream handshake probe correction

`captures/rustydream-516.1687-handshake-reject.json` was initially classified
as a rejected handshake because the server reached EOF while waiting for phase
one. The wire capture proves the opposite: Dream Seeker accepted RustyDream's
52-byte reply and sent a complete 57-byte `0x001a` frame 62 ms later. That frame
declares 51 payload bytes, including its final checksum `c3`, and decrypts
successfully to 50 plaintext bytes under the negotiated key.

The failure was entirely in RustyDream's reader: its phase-one decoder expected
an invented extra checksum byte outside the declared length. The corrected
decoder consumes exactly `6 + declared_length` bytes. This capture also repeats
the client extension `00 00 a0 c0` with no tail, correcting the earlier manual
transcription.

Replaying one client hello to the controlled official DreamDaemon twice produced
valid server handshakes of different declared lengths (32 and 84 bytes), with
different padding runs and key contributions. This confirms those values are
dynamically generated by the official server. It does not show that randomness
is required for client acceptance: Dream Seeker accepted RustyDream's fixed,
capture-derived 48-byte payload. Dynamic generation should nevertheless replace
the pinned probe fixture before production use.

## Other interactive-session leads, not specifications

Public forum traffic indicates packet type `0x15` may precede `0x83` in some
BYOND-to-BYOND connections and discusses encoding/encryption negotiation. This
is a lead only. It is not enough to assign a packet name, define its fields, or
assume a Dream Seeker connection follows the same sequence.

The generic `00, packet-id, u16be length, payload` shape is useful for capture
triage. Until verified against pinned client builds, it must not be assumed to
cover every packet, nor should arbitrary unknown packets receive a response.

### Capture-backed initialization encoder

RustyDream can now encode arbitrary post-handshake server frames with the
confirmed per-frame RUNSUB reset and declared-checksum convention. After a
validated `0x001a`, the research server sends the five-frame official prefix
`0x003b`, `0x00ef`, `0x000e`, `0x006a`, `0x00cd` and validates the next client
sequence and canonical empty `0x00b7` acknowledgement. These packets now pass
through canonical typed dispatch and encoder APIs; bounded ignored extensions
remain lossless where the receiver does not consume them.

The pinned probe-world bootstrap has now been accepted live by stock Dream
Seeker 516.1687. Three independent connections produced the expected ordered
client responses `0x000b`, `0x000d`, and `0x0019`; RustyDream validated their
per-connection sequence progression and then sent final `0x0018`. Login text
and verb registration use typed encoders. Appearance, map, lifecycle, and
server-information payloads are strictly decoded, statefully validated, and
re-encoded; golden fixture bytes remain only as byte-identity regressions.

`captures/official-516.1687-resource-v1.json` and
`captures/official-516.1687-resource-v1-hit.json` provide cache-miss and
warm-cache runs of the same probe. Both contain server `0x00fe` and `0x0084`;
they are therefore not resource bytes requested only on a miss. Only the miss
adds client `0x003c`, then client `0x009f` after initialization, followed by two
server `0x009f` frames. The `0x009f` exchange is the resource metadata/content
protocol, while `0x003c` selects the zero-based `0x00fe` registration that
binds subsequent requests.

The invariant payload boundaries are now typed. `0x00fe` is
`registration-index:u32le | filename:NUL`; a headless two-resource official
world emitted indices 0 and 1 in `browse_rsc()` order, establishing that the
formerly opaque prefix is a zero-based registration index. The filename is
the second argument supplied to `browse_rsc()`. `0x0084` is
`html:NUL | browse-options:NUL | opaque-tail:u8`; the controlled sample's
options are `window=resource_probe;size=320x200` and its tail is zero. Both
typed encoders reproduce the official hit and miss plaintext exactly. This
also disproves treating the whole `0x0084` payload as bare HTML: the options
and final control byte are part of the packet contract.

The two resource sessions have byte-identical `0x00fe` and `0x0084` payloads.
Their `0x0072` payloads differ in a four-byte region after the `SR` marker, but
those sessions came from separate official world launches. Three additional
connections to one continuously running official protocol-probe instance all
produced the same four-byte word (`0x5f1e78cf` little-endian on the wire) while
their client keys, server key contributions, derived session keys, and initial
sequence values all differed. The word is therefore not derived from those
per-connection handshake values. Current evidence supports an instance-scoped
lifetime, not a per-session lifetime or any resource-id interpretation.

The conservative typed `0x0072` boundary is now `world-name:NUL | "SR" |
zero[10] | instance-word:u32le | remainder`. The 60-byte remainder in every
controlled sample further decomposes as `01 00 00 | interface-name:NUL | 04 02
| zero[6] | opaque-word:u32le | token:NUL | 04 02 00 00`. The observed values
are interface `default`, opaque word `1`, and a stable 32-character ASCII hex
token. Corpus-wide validation now proves the token is exactly 32 lowercase hex
digits, and the codec exposes both its wire spelling and decoded 16-byte value.
The fixed leading/marker/suffix bytes are rejected when altered, and both the
tail and remainder have canonical lossless encoders.

Across all 16 official 516.1687 captures containing `0x0072`, the token is
`c2d87b11ceb54461753f8434311d9a80`, despite independently launched worlds,
different DMBs, resource sets, resource hit/miss state, world names, and
instance words. It is absent as a literal from the installed DreamDaemon and
BYOND core binaries and is not the MD5 of either binary. This rules out a world,
connection, instance, or advertised-resource identity. Its placement beside
the interface name and MD5-shaped encoding makes an interface/default-skin
digest plausible, but no custom-interface capture exists to prove that
derivation. Implementations must therefore preserve or explicitly configure
the value rather than deriving it from the session key, instance word, DMB, or
RSC.

Offline binary tracing, exact MD5 routine addresses, negative derivation
results, and the remaining generator proof obligations are recorded in
[`server-information-static-516.1687.md`](server-information-static-516.1687.md).

The miss request decrypts to `e4a5769b ffffffff 00010000 00`: resource id
`0x9b76a5e4` (little-endian), a `0xffffffff` sentinel, a little-endian value
`256`, and a trailing zero byte. The meaning of the latter fields is not yet
established.
The preceding `0x000e` cache advertisement is the same id plus a zero byte.
An official two-resource headless capture emitted a single ten-byte `0x000e`
containing two consecutive `id:u32le | resource-type:u8` records, in registration
order, with no count prefix or terminator. The list codec now accepts any
multiple of five bytes (including the previously documented empty form). Text
fixtures use type 0; a controlled PNG uses type 6, exactly matching the type
byte in its compiled `.rsc` entry.
Both server `0x009f` replies repeat that identity. Their common header is
`id:u32le | 0xffffffff | part-index:u32le | part-count:u32le`. Part zero then
contains `01 | content-length:u32le | 00 | filename:NUL |
"##action=load_rsc" | 00 00`; part one contains `zero:u32le | resource-bytes`.
The v1 sample misleadingly had equal content and metadata-region lengths (45).
The independent v4 sample proves the metadata word is content length: it is 64
while the filename/action layout is otherwise the same. The two-part form is
fully typed and golden-tested. Large binary resources use the extended frame
envelope, gzip metadata, and strictly increasing indexed pulls described below.

A headless 658,295-byte PNG probe crossed the framing boundary without a GUI
client. Its advertisement was `id=0x3f607aa3,type=6`. Requesting that id yielded
a 55-byte `0x009f` metadata frame with the same common four-word header shape,
but a distinct transfer id `0x96687a90`, `part-index=0`, and `part-count=3`.
This proves that the first word is a transfer id for chunked binary resources
and that `part-count` genuinely describes a multipart exchange. Its metadata
is type-specific: the length word is 658,363, exactly the complete compiled
`.rsc` size, followed by `resources:NUL`, `##action=load_rsc`, and nine trailing
bytes. The text-resource filename parser therefore must not be applied to this
variant. The final four metadata bytes are `658586:u32le`, the total compressed
content length, preceded by byte `1`.

Parts 1 and 2 are pulled with client `0x009f` requests using the metadata's
transfer id. The request tail is now established as `reserved-zero:u8 |
part-index:u16le | reserved-zero[2]`: indices 1 and 2 retrieve the corresponding
parts. Large server payloads use a `0x00a0` six-byte wrapper containing
`inner-type:u16be | encoded-length:u32be`, immediately followed by that many
RUNSUB-encrypted bytes without another ordinary envelope. Part 1 has encoded
length 523,797 and plaintext length 523,796: its 20-byte common resource header
is followed by the fixed maximum 523,776 (`0x7fe00`) data bytes. Part 2 has
encoded length 134,831 and plaintext length 134,830, carrying the remaining
134,810 bytes. The data lengths sum to 658,586 exactly. The part bodies begin
with gzip magic. Concatenating and decompressing them produces exactly 658,363
bytes, agreeing with both metadata and the gzip ISIZE trailer. The gzip trailer
is `71 ac 47 34 bb 0b 0a 00`, hence CRC32 `0x3447ac71` and ISIZE 658,363.
The decompressed transfer is a DreamDaemon-generated resource bundle rather
than a byte-identical compiler `.rsc`: it has the same length but a different
SHA-256 and differs from the entry type/id region onward. No separate checksum
exists in the observed metadata; integrity is supplied by the gzip trailer.
The metadata byte after the action is compression mode 1 and its following
word is compressed length; both are now typed.

A second 511,695-byte PNG produced a 511,763-byte resource bundle, compressed
length 511,941, and `part-count=2` (metadata plus one content part). Together
with the larger probe's three parts and exact `0x7fe00` first data part, this
independently confirms that content is split at 523,776 bytes.

### Decompressed resource bundle framing

The decompressed DreamDaemon bundle retains the compiler `.rsc` entry boundary:
`body-length:u32le | outer-kind:u8 | resource-type:u8 | resource-id:u32le |
opaque-u32[2] | content-length:u32le | name:NUL | content`. `body-length` counts
from `resource-type` through the final content byte, so a complete entry is
`body-length + 5` bytes. `content-length` exactly determines the bytes after the
name, and consecutive entries require no bundle-level count or terminator.
The parser enforces both lengths and supports incremental tails; the encoder
round-trips all fields losslessly.

DreamDaemon transformation is selective. In the large PNG
sample, compiler type `0x06` becomes `0x86`, compiler id `0x3f607aa3` becomes
bundle id `0x3f3e4605`, and the content bytes differ, while record length,
outer kind, both opaque words, content length, and name remain structurally in
place. Fresh full transformed transfers subsequently proved the reversible
stateful XOR algorithm and transformed-id derivation documented in
`resource-transformation-516.1687.md`; the resources crate implements both
directions. The `resources` string in compressed metadata is a
transfer namespace; it is outside the decompressed entry list and does not
replace each entry's original name.

A separate 595,345-byte DMI/icon probe confirms the type-bit relationship:
compiler type `0x03` becomes bundle type `0x83`, compiler id `0x40550932`
becomes bundle id `0x51e1f294`, and its content is likewise transformed. Thus
bit 7 marks the observed DreamDaemon-transformed binary bundle entry and the
low seven bits retain the compiler resource type. The DMI transfer otherwise
uses the same `resources` namespace,
gzip mode, indexed pulls, and `0x7fe00` chunk boundary as PNG.

Text resources provide the control case. Their compiler type and advertised
type are zero, and the small `0x009f` content reply carries the original bytes
unchanged without the compressed bundle path. The binary transformed id is the
same four-byte stateful transform applied to the little-endian compiler id with
fixed seed `0x45dd0ba6`; this derives both retained id pairs exactly. No local
sound fixture was available for this pass.

A two-binary-resource world advertises both independent compiler ids/types in
one packed `0x000e` and registers filenames at indices 0 and 1. However,
synthetic initial requests using either advertised id—and varying the request's
u16 field from 1 to 2—both returned the same first-resource metadata and the
same instance-scoped transfer id. This negative result proves the known
13-byte request fields are insufficient to select the second binary resource.
It is premature to claim separate per-resource transfers or a shared namespace
bundle; another cache/session selector remains unknown.

Further one-variable trials leave that conclusion intact. Sending one versus
two `0x003c` readiness messages, changing the request sentinel, reserved prefix,
reserved suffix, and u16 field independently, and completing all parts of the
first transfer before sending another `0x003c` plus a second request all return
the identical first-resource metadata and transfer id. The server accepts these
variations rather than rejecting them, so none of those fields alone is the
registration selector. Reproducing the client-side cache state embedded in the
opaque phase-one payload is now the strongest remaining lead.

Explicit transfer-completion trials also fail to advance the multi-resource
queue. After retrieving final part 2 of a three-part transfer, synthetic
`0x009f` terminal messages using part index `part-count` (3) or `0xffff`, and
using either the transfer id or original advertised id, were accepted without
disconnect. A following readiness message and second-resource request still
returned byte-identical first-resource metadata and the same transfer id. The
known request shape therefore has no evidenced terminal-ack form; completion
must use another packet/state transition or the synthetic phase sequence omits
a client acknowledgement emitted after consuming the bundle.

Reinspection identified a flaw in those second-resource trials: every
synthetic `0x003c` carried `00000000`, including the message preceding the
second request. A corrected controlled trial completed both content parts for
registration zero, then sent `0x003c` payload `01000000`. DreamDaemon responded
to the following request with registration one's DMI metadata and a distinct
transfer id (`0x22226767`, versus first transfer `0xe5ef4167`) in the same
server instance. `0x003c` is therefore a strict four-byte little-endian,
zero-based `0x00fe` registration acknowledgement/selector. It advances the
pending resource independently of the resource id placed in the subsequent
`0x009f`. The protocol crate now provides a typed strict codec, and the
headless peer exposes separate first/second registration words.

RustyDream's protocol/server path now mirrors that state transition. A session
stores the most recent validated registration index and routes the following
`0x009f` exchange through that registered resource. Plain resources retain the
two-frame metadata/content response. Pre-gzipped binary bundles use the proven
compressed metadata form, `0x7fe00` content chunks, one-based content part
indices, and the `0x00a0` extended envelope whenever an encoded part exceeds
the ordinary 16-bit frame length. A synthetic two-resource test selects index
one, produces a three-part transfer, and decrypts its first large chunk.

### Session termination and transport failures

Controlled headless 516.1687 trials establish a directional server `0x0000`
form with a strict two-byte little-endian reason code. An empty client `0x0000`
quit receives server `0x0000` payload `0000` and then an orderly close. A frame
with a deliberately corrupted RUNSUB checksum receives payload `0b00` and is
then reset. Previously captured malformed command/verb messages receive
`0200`, so the typed reason-code mapping is clean `0`, rejected packet `2`, and
invalid checksum `11`; other values remain representable as unknown.

An otherwise valid frame whose sequence is advanced by one is reset without a
server rejection frame. An unknown type `0xffff` is likewise reset without a
frame. Sending only three bytes of a seven-byte encrypted frame leaves the
connection open for the bounded 1.2-second observation, showing that
DreamDaemon waits for the declared frame rather than immediately rejecting a
partial header. A fully initialized idle connection remained open and emitted
no keepalive for 20 seconds. This establishes only a lower bound on idle
timeout, not that sessions never time out. Multiple fresh handshakes against
the same daemon succeeded after clean, reset, and partial-frame connections,
so these failures do not poison subsequent session state.

Handshake rejection uses a separate unencrypted server `0x0000` payload because
no session key exists yet: `reason:u16le | minimum-version:u32le`. Declared
client handshake payload lengths zero and 17 receive `0500 ea010000` (reason 5,
minimum version 490). Lengths 18 and 21 and a wrong initial packet type close
without a response; the official 22-byte payload and a 23-byte payload receive
server handshakes, so extensions are accepted once the required baseline is
present. A header declaring 65535 bytes but supplying none remained waiting for
the bounded 1.2-second observation. Version 515, build 1686, and minimum-version
275 variants all received server handshakes rather than immediate rejection;
support policy is therefore not a simple equality check against 516.1687.
Half-closing the client write side immediately after a valid handshake caused
an orderly close without a server handshake response.

The disconnect and pre-key rejection namespaces must remain separate. The
pinned client consumes exactly two bytes for an ordinary keyed `0x0000`, but
exactly six bytes for the pre-key form. Its receive branches terminate the
session after either form; the numeric value selects a diagnostic rather than
continuation behavior. The target-backed ordinary meanings are `0` clean,
`2` rejected packet, `6` invalid initialization, and `11` invalid RUNSUB
checksum. The only target-backed pre-key meaning is `5`, baseline handshake too
short, followed by the advertised minimum version (`490`). No retained pinned
switch evidence defensibly names the other numeric slots, so both codecs retain
them as typed `Unknown(u16)` values rather than importing historical-version
labels or conflating them with silent-reset cases. Wrong handshake type,
wrong sequence, unknown active selector, and several wrong-phase forms produce
no rejection payload at all and are represented by the separate silent-reset
policy.

Quit payload contents are ignored by the pinned server: empty, one NUL, two
NULs, and one `ff` byte all received clean reason 0 followed by close. The
client quit decoder consequently classifies the capture-backed empty/NUL forms
and conservatively retains other accepted forms as opaque.

Reusing the immediately preceding initialization sequence (`0xbad8`) for a
post-initialization quit is treated like the sequence-plus-one case: reset with
no rejection frame. On a resource-free world, `0x003c` index one receives
disconnect reason 2 and an orderly close. RustyDream now mirrors this typed
rejection for malformed or out-of-range registration selections.

Dedicated phase mutation establishes that an empty, correctly encrypted
`0x001a` receives disconnect reason 6, while changing its type to `0x001b` or
sending early `0x0002`, `0x0081`, or `0x003c` closes without a rejection frame.
Duplicating the valid `0x001a` with its original sequence resets the
connection. Early `0x009f` is exceptional: it receives a 25-byte all-zero
resource response header and the server continues waiting rather than closing.
At phase two, changing `0x00b7` to `0x00b8` receives reason 2; adding one opaque
payload byte to the correct `0x00b7` is accepted.

The three initialization response types are not enforced as a strict ordered
triple. `input,view,ack` succeeds, `view,view,ack` also reaches `0x0018` (and
elicits an additional `0x0009`), and shortened view/input bodies or a one-byte
ack body are accepted. These messages therefore act as independent state
signals with payload tolerance, not a rigid parser state sequence. The
headless peer exposes phase type/body, duplicate phase one, response order, and
per-response payload controls so these boundaries remain reproducible.

Completion depends only on receiving `0x0019`, not on seeing view/input first.
`input,input,ack` and `ack,ack,ack` both reach `0x0018`; conversely
`view,input,input` remains connected but produces no `0x0018` for at least the
five-second read bound. The correct `0x00b7` also accepts a controlled 256-byte
opaque payload. RustyDream now ignores phase-two payload bytes, tolerates and
reorders view/input signals, drops early verb/Topic signals, and completes on
the first initialization acknowledgement.

An early verb or Topic sent after `0x00b7` but before `0x0019` receives no
immediate response. Continuing with correctly sequenced initialization reaches
`0x0018`, but the early verb produces no `PROBE ping` output and the Topic
produces no response: both are dropped, not queued for post-initialization
execution.

The early-`0x009f` response has an exact typed placeholder body:
`zero[12] | part-count:u32le=1 | zero[9]` (25 bytes total). It resembles a
zero-identity empty resource content header, but no semantic resource identity
is assigned without further evidence.

Direct parsing rules out the alternative that the first transfer already
groups both advertised binaries. The two-resource world's first gzip stream is
658,586 bytes and decompresses to exactly 658,363 bytes. The bundle parser finds
one entry, consumes the entire stream with no tail, and reports only transformed
PNG type `0x86`, id `0x3f3e4605`, name
`.tmp-opendream/.github/assets/screenshot3.png`, and 658,295 content bytes. The
DMI entry is absent. Transfers are therefore per resource (or per one-entry
group) in this fixture, and the repeated first transfer genuinely means the
server-side pending-resource queue has not advanced.

The public request constructor consequently covers only the demonstrated
ordinary part request: `resource-id | 0xffffffff | 00 | part-index:u16le |
00 00`. Its validator rejects changes to the invariant fields. Static string
and dispatch-table analysis yielded no distinct cancellation, byte-range,
resume, cache-invalidation, or server-error selector. Those operations are not
aliases for special part indices: experiments with `part-count` and `0xffff`
already failed to produce completion semantics. They remain intentionally
unimplemented until a passive capture demonstrates a wire form.

The pinned `byondcore.dll` ordinary server-to-client receive switch gives a
stronger negative result for cache mutation. Its selector table dispatches
`0x000e` to `0x1003ff7e`, a thin wrapper around `0x10042de0`, and `0x00fe` to
`0x1004027e`, a thin wrapper around `0x10042ba0`. The `0x000e` routine consumes
the reader to exhaustion as an untagged sequence of exactly `u32` plus `u8`
records. It looks up every record in the resource table, tests properties on
the match, counts misses, and then advances cache negotiation. There is no
operation discriminator, variable-length record, delete branch, or
invalidation branch. The `0x00fe` routine similarly consumes repeated fixed
resource/name records and updates the sorted resource-name table; it has no
cache-mutation subcommand.

In the same switch, byte selectors `0x009f` and `0x00a0` share the fallback
target rather than an ordinary packet handler. This agrees with the separately
decoded extended-frame transport and is not evidence for resource error
packets. Together with retained captures, the exhaustive fixed-record parsing
closes deletion/invalidation as a `0x000e` or `0x00fe` subform for 516.1687.
The library therefore continues to reject invented cancel, range, resume, and
error aliases in reserved request fields.

Static inspection of the pinned desktop binaries finds the relevant client
subsystems but does not yet establish an outbound completion frame. Exported or
embedded symbols include `DungClient::ResourcesReceived_CIO(byte)`,
`DungClient::ImportResources`, `DungClient::ResetCache`, and `CacheList`
methods for file CRC lookup/update. `byondcore.dll` also contains the diagnostic
`Required resources received.` beside `load_rsc`, `resources`, and gzip code.
The exported base `ResourcesReceived_CIO` implementation at RVA `0x7bb0` is only
a `ret 4` virtual stub; the real Dream Seeker override is not exported and no
corroborated packet-builder call was recovered from the stripped executable.
Consequently no new completion packet was sent: treating a guessed opcode as
evidence would contaminate the state-machine results.

`rd-pe-rtti` now provides a reusable read-only PE32/MSVC RTTI scanner. It maps
raw offsets/RVAs, resolves named type descriptors, base-class arrays, class
hierarchies, complete-object locators, locator back-pointers, vftables, and
executable slots with static xref counts. For pinned Dream Seeker SHA-256
`ABFD4412E0E22D2E91FB919BD6C1BED449AAF0A909242EA73A63DEB9F2F614FA`, it
resolves `DungClient` type descriptor `0x004b350c`, `CWclientDlg` descriptor
`0x004b34d0`, the derived hierarchy at `0x00495df8`, and `CWclientDlg`
subobject vftables at `0x0048dc98` (offset 0), `0x0048de30` (offset `0xa8`),
`0x0048dee8` (offset `0xac`), and `0x0048e0a0` (offset `0xc4`). The `DungClient`
base descriptor uses member displacement `0xac`, making `0x0048dee8` the
highest-confidence callback table. Matching the exported base stub VA
`0x10007bb0` against the pinned `byondcore.dll` `DungClient` table places its
two identical-code-folded users at slots 101 and 105. The export table says the
shared stub implements both `ResourcesReceived_CIO(byte)` and
`WorldUrl_CIO(byte)`, so the base table alone cannot distinguish the names.

The corresponding `CWclientDlg` targets in its offset-`0xac` table are
`0x0046f2b0` (slot 101) and `0x004623b0` (slot 105). Slot 105 is the
high-confidence `ResourcesReceived_CIO` override: it reads the byte argument,
loads a resource-state object from `this+0x2870`, and dispatches to
`0x00425d90` for a nonzero value (with two zero arguments) or `0x00429010` for
zero. Slot 101 is only an adjustment/import thunk (`this += 0x24f0`), making it
the likely `WorldUrl_CIO` override. This identifies the completion callback but
does not establish a completion frame. Offline disassembly of the two slot-105
branches shows that the zero branch (`0x00429010`) only clears resource-state
flags and conditionally calls an imported notification/logging routine. The
nonzero branch (`0x00425d90`) marks resource state ready, copies local strings,
records a clock value, and schedules a callback/timer; there is no immediate
packet construction or direct network-send call in either path. The prior
assumption that `ResourcesReceived_CIO(true)` itself transmits an ACK is
therefore unsupported. Any later outbound transition must be traced from the
scheduled callback/state machine; no opcode is inferred from address proximity.

The scheduled target `0x00428550` is not a deferred resource sender. Its calls
resolve to `TimeLib::Now`, `TimeLib::TimeMinus`, `TimeLib::TimePlus`,
`TimeLib::FracSeconds`, `CDialogSK::SetTransparent`, and
`GlobalTimer::Abort`; its arithmetic drives an adaptive window-transparency
fade. This closes that static path without finding a network call and shows
that `0x00425d90` is transitioning Dream Seeker's post-resource UI rather than
advancing the server resource queue itself.

For repeatable comparison, `rd-pe-rtti` accepts repeatable `--target-va`
arguments (hex or decimal) and annotates matching slots, plus repeatable
`--inspect-slot` indices to print the same slots from derived tables. Set
`--slots` above the largest requested index (for this callback, at least 106).

The archived `0x001a` corpus gives that lead a precise boundary. All 50 bytes
are identical across captures from this machine except bytes 23..27, a
little-endian word. It remains constant across repeated connections to one
official world (including all verb captures) but changes between independently
launched login/resource worlds; cache hit versus miss does not change the other
46 bytes. The typed decoder therefore exposes `machine-stable[23] |
world-scoped-word:u32le | machine-stable[23]`. “World-scoped” describes the
observed lifetime only; it is not yet named a checksum or cache id. The headless
peer can override it for controlled trials.

It is not the `0x0072` instance word. Across the corpus the pairs differ—for
example repeated-world phase/instance `0x1f62e7cb/0x5f1e78cf` and verb-world
`0x2346fbc3/0x0b1475c7`—and neither equality nor a constant XOR relationship
holds. Against one hidden multi-resource world, phase-word overrides of zero,
the current server instance word, and two archived official-world values all
produced byte-identical `0x000e`, hit-form `0x006a`, `0x0072`, and resource
metadata/transfer selection. The unauthenticated 516.1687 server therefore does
not use this word as a resource-cache selector or challenge response in the
tested path. Its world-scoped lifetime is proven; its purpose remains opaque.

Standard MD5 and SHA-256 digests of original content, compiler `.rsc`, and
decompressed bundles do not expose the compiler or transformed bundle ids as a
direct digest prefix in either byte order. The gzip CRC32 is a bundle-integrity
value rather than either observed id.

RustyDream now has golden-tested request, advertisement, metadata, and content
codecs. The metadata/content encoders reproduce the independent official v1
and v4 `0x009f` plaintexts exactly. The research server can
advertise a harmless resource, accept `0x003c`, parse `0x009f`, and send the
two-part response. A live client accepted the advertisement/readiness flow,
but did not request an invented resource id; unlike the official compiled
probe, the relationship that produces the advertised 32-bit id is not known.
Consequently a fresh miss followed by a confirmed hit is still pending either
decoding that id derivation or importing an unseen compiler-produced resource
entry. Sending a bare `0x0084` HTML body was also disproven: it caused a client
reconnect, demonstrating that its capture payload needs additional ordering or
state despite decrypting as HTML.

The registered verb is visible to the client, but no safe automated Dream
Seeker UI-input driver is present. The missing trigger is a user/client command
or menu activation of `Protocol Ping`; once triggered, its sequenced CtoS frame
can be captured and promoted to a typed invocation decoder.

### Official resource IDs and live ordering

A decisive 516.1687 differential used two byte-distinct 32x32 DMI/PNG files:
`distinct-a.dmi` SHA-256
`e72e6366a9e7b7c3d182115e81d11a45c6a54f8387a1527dd66a647e4dcb7950`
and `distinct-b.dmi` SHA-256
`1de22ed50d59d54cb5ff2ec3c69119ea9848da1c13fa6e5bc9776ae3cf669391`.
The AB world compiled them to cache entries `dc 32 0e 2c 03` then
`ed 07 9b 04 03`; reversing all resource use produced those exact five-byte
entries in BA order. The matching `0x00fe` packets were index 0/A then 1/B,
and index 0/B then 1/A. Appearance `0x0026` records followed the same table:
AB assigned icon indices A=0 and B=1, while BA assigned B=0 and A=1. Thus the
appearance field is decisively a zero-based resource-registration index, not a
content-derived ID. Both probes used the synthetic client and separately
tracked hidden DreamDaemon processes; no Dream Seeker was launched.

The resource id is directly loadable from official `.rsc` output: each outer
entry begins `length:u32le | outer-byte:u8`; its content begins
`type:u8 | unique-id:u32le`. Controlled official 516.1687 compiles produced
v1 `0x9b76a5e4`, v2 `0x66332c40`, v3 `0x21dfb069`, and v4 `0xbf886d72`.
These are retained as fixtures; RustyDream no longer guesses an id.

Live testing also corrected the cache-miss ordering to client
`0x000b,0x000d,0x0019,0x003c`, server `0x0009,0x0018`, then client `0x009f`.
RustyDream now waits for and validates `0x003c` before sending completion.
Fresh compiler-generated v3/v4 advertisements reached that checkpoint, but
the client did not emit `0x009f` and later reconnected. Thus miss-to-hit is not
yet verified. The remaining difference is in the surrounding resource/browser
session state (likely fields in `0x0072`, `0x00fe`, or `0x0084`), not the id or
the already golden-tested two-part `0x009f` reply encoding.

An additional clean `resource_probe_v4` miss capture narrows this further. Its
initial cache negotiation is `0x000e(id || 00), 0x00cd`; the corresponding warm
cache session is `0x000e(id || 00), 0x006a(04 00 00 00 00 00 00 00), 0x00cd`.
Thus the eight-byte `0x006a` is a cache-hit acknowledgement and must not be sent
for a miss. The v4 miss also proves the complete order
`0x0019, 0x003c, server 0x0009/0x0018, client 0x009f` and reproduces the
little-endian id `0xbf886d72` loaded from `resource_probe_v4.rsc`.

A RustyDream-only v5 id (`0xfc88f994`) was then tested with the miss ordering
and the remainder of the v4 world bootstrap replayed exactly (apart from the
new world/resource names and id). Dream Seeker sent `0x003c` but still did not
send `0x009f`. This rules out the former mixed protocol-probe map/bootstrap and
the erroneous hit-only `0x006a` as individually sufficient causes. The four
bytes after the `SR` marker and twelve zero bytes in `0x0072` are stable across
connections to one DreamDaemon instance but change when that daemon is
restarted; they are therefore an **instance word**, not a per-connection nonce.
The remaining leading hypothesis is an undiscovered relationship between that
instance word and advertised resource/cache state, possibly another opaque
field generated when DreamDaemon loads the `.rsc`.

## Prototype investigation plan

1. Pin and record exact Dream Seeker and DreamDaemon version/build numbers.
2. Compile a minimal world with one icon, one turf, login text, and one verb.
3. Capture loopback TCP while connecting stock Dream Seeker to stock
   DreamDaemon. Also capture `?status` as a control sample.
4. Repeat while varying exactly one input: connection topic, client version,
   key/login state, map dimensions, resource cache state, then verb invocation.
5. Record directional byte streams and TCP reassembly, redact credentials and
   tokens, and write hypotheses separately from confirmed fields.
6. Replay only client-originated prefixes against a disposable local prototype;
   never forward captured credentials or contact third-party servers.
7. Turn each confirmed field into a golden-vector test and fuzz every parser.

### Local baseline available

The development machine has BYOND 516.1687 installed, including `dm.exe`,
`dreamdaemon.exe`, and `dreamseeker.exe`. That is a useful first pinned baseline,
but captures from it must be labeled **516.1687**, not generalized to all 516
clients. No binary inspection or decompilation was needed for the initial Topic
implementation.

## Sources

- Official BYOND guide, world communication semantics:
  https://secure.byond.com/docs/guide/chap08.html
- Official BYOND reference, client connection and Topic semantics:
  https://secure.byond.com/docs/ref/info.html
- BYOND forum post containing the PHP `0x83` request layout:
  https://www.byond.com/forum/post/2017937
- Independent Python implementation of the same layout:
  https://gist.github.com/optimumtact/ebd703c4ac7a5a5c5f266b4f6ccbf06f
- BYOND forum discussion showing the typed response outline and big-endian
  request length requirement: https://www.byond.com/forum/post/1928990
- BYOND forum discussion mentioning `0x15`/`0x83` negotiation observations
  (unconfirmed for Dream Seeker): https://www.byond.com/forum/post/2158640
- Unofficial BYOND data-format research; useful leads, explicitly incomplete:
  https://github.com/20kdc/byond-data-docs
- Specific incomplete protocol notes used by the experimental handshake parser:
  https://github.com/20kdc/byond-data-docs/blob/master/protocol/Protocol.md

## Open questions

- What produces the `0x0072` interface token and the resource/compiler ids?
- What account/authentication roles, if any, belong to the opaque common bytes
  in client phase one `0x001a`?
- What values occupy the uncaptured command/reference and uncommon visual,
  lifecycle, visibility, filter, and sound branches?
- What cleanup timing does Dream Seeker use after a mid-content resource
  interruption, and what is the exact official idle timeout?

## Appearance and map packet boundaries (516.1687)

This section previously described the first structural probe and is retained
only as a navigation point. The production codecs now parse the complete
bounded appearance core, optional-mask fields and filters; typed `0x0009`
assignment controls; the twelve-word non-square view layout; and all retained
map/lifecycle forms. The authoritative current field tables, state invariants,
and remaining unknowns are in `map-appearance-516.1687.md` and
`world-stream-state-516.1687.md`. The packet-by-packet completion status is in
`packet-catalog-516.1687.md`; the older fixed-six-byte/opaque-tail description
must not be used as an implementation grammar.
