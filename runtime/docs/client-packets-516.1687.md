# BYOND 516.1687 client-to-server packet catalog

This catalog separates direct 516.1687 evidence from older public research.
All interactive packets after the initial `0x0001` carry the encrypted framing
and sequence rules described in `protocol.md`. Payload integers below are
little-endian unless explicitly stated otherwise.

No GUI automation is required to reproduce the listed evidence: the 516.1687
rows come from the checked-in TCP captures and `rd-decrypt`; the verb samples
come from the public-domain `byond-data-docs` corpus.

| Type | Proposed name | Evidence | Payload status |
| --- | --- | --- | --- |
| `0x0000` | Quit | Direct 516.1687 capture; older public research | Empty in two checked-in command captures; one NUL reported in older clients. Both forms are decoded. It is not a command/verb packet. |
| `0x0001` | Handshake | Direct 516.1687 captures | Typed. The 516 extension makes the body 22 bytes rather than the older documented 18. This packet is not sequenced/encrypted like later C-to-S frames. |
| `0x0002` | Command event / registered verb | Direct synthetic-client differential and controlled desktop 516.1687 capture | The first LE word selects the form. `2` is a registered verb (`verb-index:u16le`, second fixed word `2`, then argument container). `0` is movement (`direction:u16le`, zero word, `0xffff`, zero word). |
| `0x000b` | View ready | Direct 516.1687 captures and receiver phase path | Exact four-byte packet; all-zero pinned readiness profile is typed and other four-byte values remain lossless unknowns. |
| `0x000d` | Initialization profile (legacy name: input state) | Direct 516.1687 captures and receiver phase path | Exact opaque two-byte profile; pinned profile is `7f 00`, with unknown combinations preserved. It is not movement or live keyboard state. |
| `0x0019` | Initialization acknowledgement | Direct 516.1687 captures and receiver path | Canonical empty body or bounded ignored extension; no flags/hash fields are consumed. |
| `0x001a` | Phase-one response | Direct 516.1687 captures and pinned serializer analysis | Exact owned 50-byte non-guest form plus strict 63..82-byte guest extension. The persistent token, world-scoped word, identity selector, Steam identity, and guest CRC are typed; only fields without proven meaning remain opaque. |
| `0x003c` | Resource registration selection | Direct 516.1687 resource captures and AB/BA differentials | Exact zero-based registration index. It binds subsequent `0x009f` metadata/content requests to the latest selected resource. |
| `0x0081` | Browser Topic | Direct headless differential against stock 516.1687, corroborated by the official 509.1316 WebClient asset | NUL-terminated byte string. Sending `?foo=bar\0` invoked `client.Topic()` with `foo=bar`. Typed and encoded. |

The modern handshake baseline is 18 bytes:
`version:u32le | minimum_version:u32le | modified_key:u32le |
first_sequence:u16le | build:u32le`, followed by a bounded extension. The
pinned 516.1687 client sends the four-byte little-endian capability word
`0xc0a00000`. The typed view distinguishes no extension, a one-to-three-byte
partial extension, and a complete capability word plus lossless trailing bytes;
the default extension limit is 4096 bytes and the exact client frame is now
encodable.

No individual bit in the client capability word has an evidence-backed name.
The capability API therefore exposes the whole word as retained unknown bits
and provides an XOR difference from the pinned `0xc0a00000` profile for audit
diagnostics. The normal target validator remains extension-tolerant. A separate
exact-provenance validator requires that captured word and no trailing bytes;
it is not the server compatibility policy, because the 23-byte differential
reached the handshake path successfully.

This structural decoder intentionally accepts the 18-byte baseline so tooling
can diagnose variants. Target compatibility is stricter and requires at least
the four-byte 516 extension. The official server's observed policy differs by
length: payloads shorter than 18 receive unencrypted reason 5/minimum 490,
lengths 18 through 21 close silently, and lengths 22 and 23 reach the server
handshake path. The extra byte in the 23-byte probe remains an opaque trailing
extension rather than being assigned a flag.

During world initialization, `0x000b` and `0x000d` are independent readiness
signals rather than command events. Their pinned values are `00 00 00 00` and
`7f 00`. Static receiver flow advances readiness state but does not establish
meanings for the four `0x000b` bytes or individual `0x000d` flag bits. The
protocol API therefore exposes `0x000d` as a two-byte profile rather than
inventing flag/reserved fields. `ConnectionState` retains the latest payload
losslessly and offers typed projections only for exact-width bodies; profile
contents never drive a phase transition.
The strict dispatcher requires four- and two-byte shapes; session policy separately
mirrors DreamDaemon's observed tolerance for shortened/variant bodies, retains
their exact bytes, and exposes a typed value only when the strict shape exists.
Repeated signals update per-connection latest state and never become movement.

The interactive `0x0081` string and stateless `0x83` Topic string can both be
viewed through `query::parse_topic_parameters`. The bounded helper accepts the
official interchangeable `&` and `;` separators, preserves ordering, duplicate
keys, empty/bare components, delimiter spelling, and raw percent escapes, and
also exposes decoded binary `%XX` values (`+` is the form-url-encoded space).
Malformed escapes and configured input/parameter/decoded-byte limits are
rejected before application routing.

Official DM reference semantics give a decoded parameter named `src` special
meaning: the default `client.Topic()` treats its value as an object reference
and dispatches to that datum's `Topic()`. The helper identifies all ordered
`src` values but deliberately keeps the reference text opaque; numeric format,
object class, validity, authorization, and duplicate-key precedence belong to
the world/runtime, not the wire codec.
| `0x009f` | Resource request | Direct 516.1687 cache-miss capture | Thirteen bytes: resource id, `0xffffffff`, request index, and an opaque tail. Typed conservatively. |
| `0x00b7` | Phase-two acknowledgement | Direct capture, rejection matrix, receiver path | Canonical empty body or bounded ignored extension; no flags/hash fields are consumed. |
| `0x0062` | Prompt reply | Direct controlled desktop 516.1687 capture | Text reply: `2:u8 | text\0 | prompt-id:u32le`. The capture replied `testing!` to prompt id 0. |
| `0x0092` | Alert reply | Direct controlled desktop 516.1687 capture | `prompt-id:u32le | selected-button\0`. The capture selected `One` for alert id 0. |
| `0x00b7` | Phase-two acknowledgement | Direct 516.1687 captures | Empty. |

## Negative results from the command captures

The files named `official-516.1687-verb-*` do **not** contain a successful verb
invocation. Their client streams stop after initialization, or contain only an
empty `0x0000` quit. Consequently they cannot be cited as evidence for a 516
verb body, command-line packet, keyboard movement, mouse events, Topic links,
or prompt replies. A later GUI-free synthetic-client experiment supplied the
missing direct 516 evidence for the zero-argument form.

## Headless `0x0002` differential

`rd-headless-bootstrap` completed encrypted login to the stock 516.1687
DreamDaemon running `protocol_probe.dmb`, then sent `0x0002` without launching
Dream Seeker. The registered packet was server `0x0011` index `3`, name
`Protocol Ping`. Sending `02 00 03 00 02 00` caused server `0x0027` text
`PROBE ping\n\0`. Four zero bytes used by the older ten-byte samples are
therefore optional for a verb with no arguments.

Changing either fixed word away from `2`, truncating below six bytes, or using
an unregistered index produced no verb output. Zero extension bytes after the
six-byte header were accepted. A nonzero byte before the first zero in that
extension prevented the zero-argument verb from running, while bytes after an
earlier zero did not affect it. This is consistent with a NUL-terminated
argument region, but that interpretation remains provisional until an
argument-taking fixture succeeds.

### Argument-registration differential

`verb_args_probe` registers these adjacent verbs:

| Index | Verb | Metadata after name |
| ---: | --- | --- |
| `1` | zero arguments | `00 00 ff 00 04 00` |
| `2` | one `text` argument | `00 00 ff 00 04 01 04 00 00 00 7d 01` |
| `3` | one `num` argument | `00 00 ff 00 04 01 08 00 00 00 7d 01` |
| `4` | one `mob|null` argument | `00 00 ff 00 04 01 81 00 00 00 7d 01` |
| `5` | one choice-list argument | `00 00 ff 00 04 01 00 00 00 00 00 40` |
| `6` | one `text|null` argument | `00 00 ff 00 04 01 84 00 00 00 7d 01` |
| `7` | one defaulted text argument | `00 00 ff 00 04 01 84 00 00 00 7d 01` |
| `8` | `text|null`, `num|null` | `00 00 ff 00 04 02 84 00 00 00 7d 01 88 00 00 00 7d 01` |
| `9` | defaulted text and number | `00 00 ff 00 04 02 84 00 00 00 7d 01 88 00 00 00 7d 01` |

This isolates metadata byte `01` as correlated with one argument and the next
byte as correlated with the declared input class (`04` text, `08` number).

### Verb labels, flags, and runtime membership

The headless `verb_metadata_probe` proves that `0x0011` metadata begins with
two NUL-terminated UTF-8 strings: description, then category. A plain verb has
both empty; `Verb Categorized` carries `Category description\0Tools\0`, followed
by the existing flags/argument tail. A strict decoder now exposes those two
strings while retaining the remaining bytes losslessly. Hidden, instant, and
popup/target probes changed that retained tail; their individual flag bits are
not promoted from a single capture.

All five declared verbs, including `set hidden=1`, received initial `0x0011`
registrations with stable dense indices 1--5 (sent in reverse declaration
order in this fixture). Scheduled `client.verbs -=` and `+=` did not emit a
new `0x0011` or a distinct verb-removal packet. Instead DreamDaemon defined a
new mob appearance and sent the ordinary `0x0007` appearance assignment; the
appearance's verb-ID membership changed from five entries to four and back to
five. Runtime verb availability therefore participates in atom appearance
state in this capture, while `0x0011` installs the session's metadata table.

The ordinary retained tail now has a bounded header: sentinel `ff 00`, flags
byte, argument-count byte, then descriptors. Plain/categorized verbs use flags
4/count 0; hidden uses flags 5/count 0, isolating the hidden bit as `0x01` in
this ordinary form. The existing one- and two-argument vectors use counts 1
and 2. Popup-disabled target uses flags `0x44`. Static receiver data flow at
`0x10047dc0` proves `0x40` is the popup-disabled bit. Bits `0x08` and `0x10`
derive a signed source mode stored separately by the client: no `0x08` yields
0, `0x08` alone yields -1, and `0x08|0x10` yields 1. Exact DM names for those
three modes remain unassigned. The API therefore exposes neutral, negative,
and positive receiver-level modes rather than speculative DM labels. Instant
uses the extended form described below and preserves other signed values.

The mob appearance membership itself is now typed at its proven marker
`01 ff ff 00 00`: count `u16le`, followed by that many verb IDs as `u16le`.
Initial membership decodes `[5,4,3,2,1]`; removing categorized ID 2 decodes
`[5,4,3,1]`; re-adding it produces five entries again with ID 2 moved to the
front. This models runtime availability without inventing a removal packet.

For target 516.1687 the receiver reads each descriptor as
`input_flags:u32le | descriptor_flags:u8 | source_metadata:u8`. Proven input
bits include text `0x04`, number `0x08`, file `0x10`, nullable `0x80`, message
`0x0800`, and color `0x00020000`; choice-list has zero input flags and carries
`0x40` in the final metadata byte. Mob/reference `0x81`, nullable/defaulted
text `0x84`, and nullable/defaulted number `0x88` are combinations. The client
uses a legacy `u16` input-flags read only before protocol version 309; it is not
accepted by the pinned-target codec. Argument source names and default values
do not appear separately in these registration vectors.

The typed descriptor view removes nullable before classifying the proven base
classes and retains unrecognized bit combinations. It names only the two
capture-backed descriptor pairs: scalar/reference `7d 01` and choice-list
`00 40`; other flag/metadata pairs remain lossless. These names describe
profiles, not a claimed independent meaning for either byte.

Instant is represented by a separate strict extended-tail decoder for the
captured nine-byte form `ff 00 80 84 02 00 00 00 00`. Static parsing corrects
the old split: `80` is the extension marker, `84 02 00 00` is a `u32le`
extended flag set (`0x284`), followed by signed source mode 0 and argument
count 0. It is not passed through the ordinary flag-byte parser. Runtime re-add ordering remains
list semantics rather than numeric sorting: removed ID 2 returns at the front,
while all other IDs preserve their relative order.
The two-argument registrations change the count byte to `02` and concatenate
two six-byte descriptors. Nullable/defaulted text uses descriptor lead `84`,
and nullable/defaulted number uses `88`; defaults themselves are not present
in this registration metadata.
The canonical instant encoder requires the low byte of the extended flag word
to remain `0x84`, matching the pinned receiver discriminator; this prevents it
from emitting an extended tail rejected by the strict decoder.
Those are registration/input-description values, not yet proven runtime value
tags.

The same six-byte invocation establishes omission/default behavior:

| Index | Result with no argument bytes |
| ---: | --- |
| `1` zero-argument | Executes. |
| `2` required text | Does not execute. |
| `3` required number | Does not execute. |
| `4` `mob|null` | Executes with null. |
| `5` choice list | Executes with null/empty despite the declared choices. |
| `6` `text|null` | Executes with null. |
| `7` text default `"fallback"` | Executes with `fallback`. |
| `8` two nullable arguments | Executes with both arguments null. |
| `9` two defaulted arguments | Executes with `alpha` and `7`. |

Absence is represented by ending the packet after the second fixed word; an
appended typed null is unnecessary. DreamDaemon applies DM nullability and
defaults after decoding that omission.

Small extensions do not yet establish an explicit-null encoding. For index 6,
tails `00`, `00 00`, and six zero bytes all execute with null, while
`02 00 00 00 00 00` does not execute. For index 8, tails `00` and six zero
bytes both execute with both arguments null. These results are equally
consistent with a terminator plus ignored padding, so the zero tails must not
be emitted as a typed null until a non-null argument succeeds.

Choice probes are similarly inconclusive. At index 5, tails `31 00`, `01 00`,
and `00 01` execute with an empty value; the literal `red 00` does not
execute. None selects `"red"` or `"blue"`, so neither ASCII digits nor a
one-byte ordinal is supported as a choice-index encoding by this evidence.

Sending the successful zero-argument body shape for indices 2 or 3 produces no
verb output and no additional prompt frame in the synthetic session. The
following argument extensions also fail to execute: bare and quoted
NUL-terminated text, type-`6` plus inline text, ASCII decimal, type-`0x2a`
plus little-endian float, and several length-prefixed text guesses. These are
retained as negative vectors to prevent accidental adoption of DMB value tags
as network argument encodings. The client may require a separate prompt/reply
exchange or a richer invocation container.

`0x0002` is index-bound: unregistered indices produce no output. Nothing in
the successful body supplies a URL or Topic string, so it cannot currently be
used as evidence for browser links or `world.Topic()` dispatch. Those remain
separate protocol questions.

The official WebClient API independently separates `input(command)`,
`expand(command)`, and `topic(topic)`. That semantic split supports keeping
textual command submission, argument expansion/prompting, and Topic links
distinct until their individual outer packet IDs are observed; it does not
supply their binary layouts.

### Controlled desktop command and argument capture

`official-516.1687-interactive-matrix.json` is a genuine Dream Seeker 516.1687
session against `interactive_protocol_matrix.dmb`. It resolves three earlier
unknowns. No input was injected or automated; the user performed the actions.

The four arrow presses emitted outer type `0x0002` with these bodies:

```text
00 00 04 00 00 00 ff ff 00 00
00 00 08 00 00 00 ff ff 00 00
00 00 01 00 00 00 ff ff 00 00
00 00 02 00 00 00 ff ff 00 00
```

The varying LE word exhausts the standard DM cardinal direction bits
(`NORTH=1`, `SOUTH=2`, `EAST=4`, `WEST=8`). Corresponding server
map/appearance updates followed the command burst, although the capture does
not preserve which physical arrow was pressed at each position. This proves
the body as
`form=0:u16le | direction:u16le | 0:u16le | 0xffff:u16le | 0:u16le` and also
shows that `0x0002` is a command-event family rather than exclusively a verb
packet.

The same session's server-supplied `0x00af` interface binds directional macro
entries such as `North+REP` to local commands such as `.north`. The four user
arrow presses yielded exactly the four movement `0x0002` records above and no
separate release frames. Thus the observed route is interface key/macro ->
local dot-command -> movement form, with `+REP` providing held-key repetition.
This does not establish a general key-down/key-up wire grammar: arbitrary key
macros may execute configured commands, and no release-specific packet was
observed.

The session API consequently reports each accepted movement body as a typed
`MovementDirection` pulse, not as persistent key-down state. It preserves
unknown/high direction bits, and does not synthesize releases or maintain a
pressed-key set. Likewise, mouse session actions now own the fully decoded
generic values and expose `MouseOperation`; the operation's statically proven
one-target/source-and-target classification is paired with producer-proven
reference roles. The serializer promotes the primary target into the fixed
kind/payload header. For two-target operations that header is the source and
the destination remains tail slot 2; for one-target operations the header is
the sole target.

The same capture invoked registered `Matrix Text` index 3 and `Matrix Number`
index 4. Both retain the proven verb header
`2:u16le | verb-index:u16le | 2:u16le`, followed by:

```text
text:   00 00 00 01 02 | UTF-8 text | 00
number: 00 00 00 01 01 | f32le
```

The text value was `Testing verb!`. The number bytes `00 00 f6 42` decode to
`123.0`, matching the entered value. The common `00 00 00 01` is consistent
with a one-value container count in big-endian order, followed by value tag
`2` for text or `1` for a 32-bit IEEE-754 number. Static analysis of the shared
desktop serializer proves tags 0 through 4 and the same value bodies used by
mouse and prompt packets. `VerbInvocation` therefore uses the common
`ClientTypedValue` codec rather than a second number/text-only parser. Its
big-endian `u32` count is bounded by remaining payload bytes before allocation,
all values must consume the packet exactly, and encoding is transactional.
Direct verb captures still prove only tags 1 and 2; accepting the other
statically proven serializer branches does not assign them speculative DM
semantics. A multi-argument capture remains desirable as an independent check
of the count interpretation.

The semantic view identifies exact tag-0 zeros as `Null` and tag 3 as a
reference descriptor (`kind:u16le | index:u16le | label:NUL`). Static client
code constructs tag 3 through its reference resolver and uses `0xffff` as the
ordinary index sentinel. The subtype-`0x11` resolver at `0x10064a50` is exact:
from its packed 32-bit client identifier it emits kind `(packed >> 24) & 0xff`
and index `packed & 0x0fff`, discarding bits 12..23. The public
`packed_reference` helper reproduces that projection. The words stay lossless
because the packed client-local namespace's relationship to world atom
references is not proven. Nonzero tag 0 remains structurally scalar.
`ClientReferenceProducerShape` distinguishes the exact stock subtype-`0x11`
range (eight-bit kind, twelve-bit index), the separate `0xffff` unresolved
sentinel, and wider lossless records that the shared decoder preserves but the
traced producer cannot emit.

The pinned trace still does not reveal the server's client-visible object-table
registration edge. `ClientReferenceRegistry<T>` therefore provides the safe
connection-local integration boundary: callers register the proven `(kind:u8,
index:u12)` key with explicit `Mob`, `Obj`, `Turf`, or `Area` class metadata,
then resolve against the verb/prompt's accepted class mask. Duplicate keys,
class mismatches, unresolved sentinels, and wider lossless tag-3 forms do not
resolve. There is intentionally no constructor from a lifecycle `u16`
reference; the retained same-session negative probe disproves that direct
equivalence. Removal supports client-visible handle lifetime/reuse without
guessing the stock allocator.

The closest lifecycle candidate, receiver section 3, is not that allocator:
it stores one secondary `u16` reference at map-icon offset `0x64`, whereas the
generic producer projects an 8-bit kind plus 12-bit index. Static call-graph
correlation recovers no shared registration or free edge. The negative boundary
is machine-readable as `CLIENT_REFERENCE_BRIDGE_EVIDENCE_516_1687`.

Prompt resolution now composes the proven pieces end to end without filling in
the missing stock allocator. `PromptInputFlags::reference_class_mask()` maps
the declared MOB/OBJ/TURF/AREA bits to registry classes, and
`PromptRequest::resolve_reference_reply()` accepts only a packed tag-3 key that
is registered on that connection with an allowed class. Unknown/stale keys,
class mismatches, unresolved sentinels, and text labels return no object. Verb
descriptors retain their existing broader `Reference` classification because
the pinned metadata trace has not separated its single `0x01` bit into all four
DM atom classes.
Live server-consumer prompts prove tag 4 is an alternate string tag: tag-2 and
tag-4 `"red"` both select the real external-list entry. Two nonzero tag-0
forms still resolve empty and are not choice ordinals. The lossless generic
codec round-trips every structurally proven tag.
`choice_selection()` exposes only the receiver-proven empty/null, tag-2 label,
and tag-4 alternate-label results. It is available on owned queued values so
verb and prompt session actions can apply declaration context without reparsing
bytes. Tag-0 nonzero and tag-3 remain `None`, preventing accidental ordinal or
object-choice aliases.
The stock prompt sender at `0x100418d2..0x100418f3` does not contain a
choice-specific conversion: it passes the already-selected `IValue` directly
to shared serializer `0x1004ba80`. This proves there is no separate choice wire
tag, but does not prove whether the native choice UI stores a non-null entry as
its text label or as a reference-valued `IValue` before queueing.
The receiver applies verb/prompt declaration metadata after generic value
decoding, so choice/list/file/resource constraints must remain outside the wire
value enum until a non-null differential demonstrates the conversion. The
reference helper exposes `0xffff` as unresolved via `resolved_index()` while
preserving both raw words and the label.

### Headless server-consumer prompt matrix

The synthetic client now waits for a live `0x0062`, extracts its issued prompt
id, and sends a shared typed value followed by that exact id. Choice prompts
accept tag-2 and tag-4 strings and resolve matching labels through the external
list. File prompts accept both tags as DM text, but `isfile()` remains false
without the stock client's separate upload/resource staging. A nullable mob
prompt converts tested zero/unresolved tag-3 descriptors to null; the same
session's lifecycle established world atom reference 1, but direct tag-3
candidate `(kind=0,index=1)` also resolved null. Tag-2 text
remains text and is not converted to a mob. Thus tag 4 is not intrinsically a
file object, and tag 3 cannot yet be equated with world atom ids. These are
server-consumer facts, not claims about stock DreamSeeker production. Exact
outcomes are retained in
`captures/headless-prompt-typed-values-516.1687/receiver.evidence.json.txt`.

### Official WebClient wire evidence

The official `509.1316_byond.zip` contains `web/webclient.dart.js`. Static
inspection (no browser/client execution) exposes its WebSocket messages as a
big-endian 16-bit type followed directly by fields:

| Type | Operation | Payload in the official asset |
| --- | --- | --- |
| `0x00d1` | command input | command plus NUL |
| `0x00f5` | expansion request | command plus NUL, control id plus NUL |
| `0x0081` | Topic | topic plus NUL |
| `0x0062` | text prompt reply | tag byte `2`, reply bytes plus NUL, prompt id as `u32le` |
| `0x0092` | alert reply | prompt id as `u32le`, selected button bytes plus NUL |

These are historical WebClient/WebSocket facts, not automatically desktop-516
layouts. The matching `0x0081` candidate was therefore tested through the
encrypted desktop transport: `?foo=bar\0` produced server text proving that
stock 516.1687 called the fixture's `client.Topic()` with `foo=bar`. Conversely,
desktop `0x00d1` with `Args Zero\0` was rejected with server `0x0000` payload
`02 00` and disconnect. Command input must remain unknown, and `0x00f5` and
`0x00d6` must not be promoted without 516 evidence.

Direct negative probes confirm that separation. Desktop `0x00f5` carrying
`Args \0input\0` and desktop `0x00d6` carrying `i32le(0) || hello\0` were
each rejected with server `0x0000` payload `02 00` and disconnect. The latter
was sent only after a genuine prompt was pending.

The input probes produce server type `0x0062` with
`title\0default\0help\0 | input_flags:u32le | descriptor_flags:u16le |
prompt_id:u32le`. Two concurrent text prompts proved prompt ids `0` then `1`.
Controlled variants yielded:

| Input class | `input_flags` | `descriptor_flags` |
| --- | ---: | ---: |
| required text | `0x00000004` | `0x0000` |
| nullable text | `0x00000084` | `0x0000` |
| nullable number | `0x00000088` | `0x0000` |
| choice list | `0x00000000` | `0x4000` |
| nullable message | `0x00000880` | `0x0000` |
| nullable color | `0x00020080` | `0x0000` |
| nullable file | `0x00000090` | `0x0000` |

The pinned receiver dispatches `0x0062` through `0x1003ed3a`. For target
516.1687 it unconditionally reads exactly three NUL strings, `input_flags:u32`,
two descriptor bytes, and the prompt id; no input-class bit causes an inline
choice/file/resource field to be read. This matches the newly typed `0x0011`
descriptor mask. The API names the discoverable class bits (mob, obj, text,
number, file, turf, key, nullable, area, icon, sound, message, anything,
password, command text, and color) while preserving unknown unions.
Descriptor `0x4000` with zero input flags denotes an external choice-list
source. Choice names and file/icon/sound resource identities are therefore
resolved outside `0x0062`. Correlation state checks proven null, number, and
text-family reply tags while leaving the unresolved resource/reference value
conversion forward-safe. Alerts instead use server type `0x0092`:
`prompt_id:u32le | help\0 | title\0 | button_count:u16le | button\0...`.
The three-button probe carried id `0` and `Yes`, `No`, `Maybe`. Static receiver
analysis at `0x1003ee5b` proves conditional reads for zero through three
buttons only. It trims empty labels from the trailing end. If the resulting
count is zero, dialog construction at `0x10013d60` substitutes one stock `OK`
button from `0x1040d29c`; otherwise the first remaining label is the default.
An empty client reply is the close/cancel sentinel independently of that
default. Counts above three are outside the receiver's three slots and are
rejected. Correlation includes synthesized `OK` and accepts empty dismissal
without claiming native-close and programmatic-cancel are distinguishable.
Both forms have bounded, zero-copy decoders and checked encoders in
`protocol::ui` as `PromptRequest` and `AlertRequest`. In
particular the historical WebClient prompt begins with an identifier, whereas
desktop server `0x0062` begins with the title; the transports are not
layout-compatible. The interactive matrix capture now proves that the desktop
client replies using the same outer selector as the request. A text reply is
`02 | text\0 | prompt-id:u32le`; alert `0x0092` is
`prompt-id:u32le | button\0`.

### File chooser and upload staging

Pinned-client analysis proves that a file prompt does not introduce a second
prompt-reply selector. The native chooser completion path at
`0x100416d0..0x1004191b` normalizes the selected native path, opens it in
read-binary mode, and stages it in the client's internal upload/resource
cache. An existing cache entry becomes internal value class `0x0d`; a cache
miss obtains the file name and registers the file before constructing the
same kind of internal value. Failures use `Cannot open %s`, `Lost crc`, or
`Failed to add upload file to cache` and do not produce an alternate wire
reply.

After staging, the path writes outer selector `0x0062`, serializes one value
through the same generic client-value serializer used by every prompt, and
appends `prompt_id:u32le`. `DungClient::CancelUpload` at `0x10087b10` is local
cache/operation cleanup and contains no direct packet construction. The cache
registration path stores the result of `FileSize` in a 32-bit field, but the
surrounding code does not prove a public maximum, overflow policy, or the
framing of the later resource transfer.

No second selector is constructed by the chooser completion, cache-hit,
cache-miss, or cancellation paths. This proves absence of an immediate
standalone upload announcement; it does not prove how the server subsequently
requests the staged bytes.

Consequently the protocol API intentionally models file input as contextual
validation on the ordinary `PromptReply`. It does not define a speculative
file-upload packet, and it does not rename shared wire tag 4 to file/path:
the final conversion from internal class `0x0d` to a particular shared wire
tag remains unproven. The nullable all-zero tag-0 value remains the supported
cancel/null representation.

For reproducibility, the official archive SHA-256 is
`5240D670E15FEF953EE0CCFBE3DC4E9E8B8619C0D16C4B240BEF1FE707C3CEAB`;
the inspected JavaScript SHA-256 is
`37DFE01D49A60F27AB221B91E510B429CFD8B0BD17EF10B79EF24E34D0255385`.

## Still needed

### Server `0x0027` incoming text

Pinned 516.1687 client static analysis maps selector `0x0027` to handler
`0x1004003e`. Its normal path calls the packet C-string reader at `0x102b89a0`,
which scans to and consumes one NUL without validating UTF-8, then passes the
raw string and the empty/default target (`0x103a72b4`) to output wrapper
`0x10083080`. The handler consumes no optional suffix. Markup delimiters and
non-printing bytes are therefore content interpreted downstream, not packet
structure. The codec preserves arbitrary non-NUL bytes, requires the sole
terminator at payload end, and applies the existing 16 MiB world-payload bound.
`IncomingTextState` records message count, latest raw bytes, and conservative
markup/control-byte classifications without claiming to implement BYOND's
downstream markup language.

Despite its name, `official-516.1687-mouse-matrix.json` contains no client
`0x0002` frames at all. The fixture's screen objects did not render, so the
requested click and drag never reached Dream Seeker's command serializer. A
conformance regression test records this negative fact so the filename cannot
later be mistaken for wire evidence.

Pinned-client static analysis does establish generator topology: click,
double-click, mouse-up, mouse-down, mouse-over, and mouse-move use a one-target
builder; drop, drag, and drag-move use a distinct source-and-target builder.
`MouseOperation::target_shape()` exposes this fact without equating target
arity with the generic-value count. The serializer promotes the first target
to its fixed header; `mouse_reference_roles()` distinguishes header roles from
the remaining destination tail. Mouse wheel follows a third construction path
with proven operation `0x1e`.
`MouseTargetShape::target_count()` exposes the proven generator arity, but does
not compare it with the total generic-value count because non-reference values
also occupy slots.

The two-target builder is now traced instruction-by-instruction through
`0x10018490`. After fixed-header source promotion its typed tail is source X,
source Y, target reference (or null), target parameter string (or null), then
source parameter string (or null). X/Y are signed producer integers converted
to tag-1 floats. `MouseSourceAndTargetSlots` validates and names these exact
slots; later revision-gated values remain lossless. The server's two-target
receiver at `0x100170af` retains the two references independently and passes
both parameter strings and coordinate values to the drop/drag handlers.

The one-target builder at `0x10017e40..0x100180c4` is also closed. For target
516.1687 it builds target followed by icon X, icon Y, packed button/modifier
byte, control name, and parameter string. Header promotion leaves an exact
five-value tail beginning at icon X. The two coordinates originate as signed 16-bit integers, while the
button/modifier field originates as a signed byte; all three are converted to
tag-1 float values. The stock producer at `0x10029600..0x10029870` strips an
optional leading semicolon from the final parameter string. The strict
`one_target_mouse_slots()` projection exposes this form and rejects other
counts or tag families.

Mouse wheel is operation `0x1e`. Its producer builds target, control selector,
parameter string, delta X, and delta Y; the serializer promotes target into
the fixed header, leaving the exact four-value tail control, params, delta X,
delta Y. `MouseWheelSlots` validates and exposes it. Offline re-audit shows the
previous receiver-argument claim came from the client event dispatcher, so DM
argument order remains unresolved. Button/modifier details remain in the
parameter string rather than being inferred by the codec.

The bytes between command reference and value count are the target's proven
`kind:u8 | payload:u32le` fixed header, not opaque metadata. Coordinate and
parameter fields remain in the typed array. The record constructor at
`0x100459e0` initializes command reference to `0xffff`, and every traced stock
mouse producer leaves it unchanged; this path has no mouse-specific reference
allocator or registry. Evidence-backed header kind 1 resolves through the
automatically synchronized appearance-assignment table using the complete
`u32` payload. Header kind 2 is deliberately not aliased to generic tag-3
table B: official probes rejected both raw and generation-packed live
lifecycle slot candidates. Mouse values are decoded with the complete shared five-tag client-value codec, so
malformed or truncated arrays and count mismatches cannot reach the server
action router. In particular,
static local-object offsets are not wire field identities.

- Captured non-null reference and list/choice selections, including how their
  resolver words relate to world atom references.
- Differentials for named verb arguments and tag 4's DM-level value class.
- Packet-level observations for command bar submission, diagonal movement,
  key down/up, mouse click, and drag/drop. Cardinal movement is now proven.
- A producer-to-outer-selector trace for generic key down/up/release; current
  static evidence ends at macro/local-command direction pulses.
- Non-null file-prompt value conversion and the subsequent staged upload
  framing; nullable prompt cancellation and alert close are represented.
- Repeated samples for `0x000d` before assigning bit meanings.

Until those exist, implementations should retain unknown payloads and reject
malformed shapes instead of treating inferred fields as authoritative.

Public semantic references used for cross-checking:

- `byond-data-docs/protocol/Protocol.md` (CC0), older `0x0002` index samples.
- BYOND WebClient Developer Reference, command/expansion/Topic API separation.
- Official BYOND 509.1316 WebClient JavaScript from BYOND's public build
  archive, historical WebSocket layouts and prompt reply behavior.
