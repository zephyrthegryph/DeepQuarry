# BYOND 516.1687 map and appearance wire notes

This records observations reproduced from the checked-in encrypted captures.
Packet bodies were decrypted with `rd-decrypt` and compared byte-for-byte.

## Initialization ordering

The stable server-to-client ordering around world creation is `0x0026` mob
appearance, `0x0009` atom/appearance association, `0x0026` client appearance,
`0x0038`, `0x003e`, `0x0026` turf appearance, `0x0061`, `0x0026` area
appearance, `0x0020`, `0x0008`, `0x0007`, `0x006a`.

After client acknowledgements `0x000b`, `0x000d`, and `0x0019`, the server
repeats the mob `0x0009` association and finishes with `0x0018`. This ordering
is invariant across the login, resource, and verb captures.

## `0x0026` appearance descriptions

The verified grammar is appearance ID (`u32le`), NUL-terminated UTF-8 name,
NUL-terminated description, a `u32le` icon resource-table index,
NUL-terminated icon_state, then appearance data. The no-icon sentinel is
`0x0000ffff`; icon-bearing appearances in the retained one-resource sessions
use index zero.
The final record is 35--37 bytes in existing no-icon fixtures. Several positions
correlate with properties, but there are not enough independent fixtures to
name them safely. Unknown bytes remain uninterpreted.

Appearance IDs are session-local dense integers in these captures: turf 0,
area 1, client 2, and mob 5. `0x0009` has the verified fixed-width body
`target_index:u32le, appearance_id:u32le, reserved:u8`. The client's mob
association is `target_index=0, appearance_id=5, reserved=0` and repeats after
acknowledgement.

Pinned `byondcore.dll` dispatch maps selector `0x0009` to `0x1003f9a9`. That
handler performs exactly two width-dependent integer reads, calls
`0x1005c090(target_index, 0, appearance_id)`, and clears bits `0x6` in the
returned client atom-table object. The helper indexes (and, when necessary,
grows) the client atom table using the full first word. It compares and stores
only the low 16 bits of the appearance word. The ninth byte is never read by
the handler, so it is retained as `reserved` rather than assigned an invented
control meaning. Index zero is the client mob in retained initialization;
nonzero indices follow the same receiver path and are now statefully tracked.
Application still requires the effective appearance ID to have been introduced
by `0x0026`, and validation remains transactional.

The protocol crate provides lossless decoders and encoders for both bodies.

## `0x003e` view/bounds record

`0x003e` is exactly twelve `u16le` values. The 3x3, view=2 fixture changes from
`[3,3,15,15,7,7,5,5,1,1,1,1]` to
`[3,3,17,17,9,9,5,5,2,2,2,2]` after setup. The 1x1 fixture similarly changes
from `[1,1,1,1,3,3,1,1,1,1,1,1]` to
`[1,1,3,3,5,5,1,1,2,2,2,2]`. Retained rectangular-view differentials and the
pinned receiver data flow below establish the per-axis layout and overscan
roles; only the precise engine purpose of the outer span remains provisional.

## `0x0007` map initialization

All current bodies are 128 bytes. The conservative split is one `u16le`, five
`u16be` values, then 116 opaque bytes. For the 3x3 fixture the prefix is
`e7 01 0001 0001 0001 0001 3046`; for 1x1 it is
`e7 00 0000 0000 0000 0001 3046`. Differing words correlate with world extent,
but are not literal dimensions and are deliberately not named as such.

The bodies differ at few positions while total length stays fixed, suggesting
a compact template/run encoding rather than one fixed record per turf. More
dimensions, z-levels, type boundaries, and movement captures are required
before a semantic encoder can replace lossless replay.

Headless 2x1 and 1x2 probes add these prefixes:

- 2x1: `e7 00 0001 0000 0000 0001 3046`
- 1x2: `e7 00 0000 0000 0001 0001 3046`

This proves the middle four big-endian words respond independently to x/y
extent or position. They are still not literal dimensions: the 3x3 case has
ones where a `max-1` interpretation would require twos.

The larger view/eye matrix resolves this prefix: byte 0 is marker `e7`; byte 1
and the next three `u16be` words are left/right/lower/upper loaded extents
around the eye; the next `u16be` is z-level; the final word is control data.
The 3x3 centered eye gives four ones, while a 7x7 centered eye with view radius
3 gives four threes. At an edge the corresponding extent clips to zero. A
typed prefix decoder now exposes these proven fields while leaving the map body
opaque.

## Turf and area composition

A homogeneous 2x2 world and checkerboard 2x2 world have byte-identical
128-byte `0x0007` initialization bodies except offset 104, which changes from
5 to 6 exactly with the client's mob appearance ID shift caused by the extra
turf appearance. Offset 104 is therefore a `u32le` initial mob appearance ID.
Crucially, `0x0007` does not carry the checkerboard composition.

The composition difference is in `0x0061`: homogeneous turf produces 15 bytes
`00000000000000000000 ffffffff02`, while the checkerboard produces 22 bytes
`00000000000000000000 020000000200000000000000`. Both share a ten-byte
header followed by a variable compressed appearance stream. The corresponding
`0x0020` area stream is identical between those fixtures, confirming `0x0061`
is turf composition and `0x0020` is area composition. The typed run codec below
applies to `0x0061`; `0x0020` has additional area-reference metadata.

Four 4x1 patterns establish the turf stream grammar and ordering. The first
`u32le` in the ten-byte header is the first tile's appearance ID. Subsequent
tiles are row-major operations: an ordinary `u32le` is a literal appearance
ID; `ffffffff` followed by byte N repeats the previous appearance N+1 more
times. Therefore AAAA encodes only `ffffffff 02`; ABAB encodes literals
`2,0,2`; AABB encodes literal `0`, literal `2`, then `ffffffff 00`; ABCD
encodes literals `2,3,4`. IDs match the dense `0x0026` appearance IDs. Typed
lossless operation decoding/encoding now covers this proven grammar.
Expansion validates the decoded tile count against `maxx*maxy*maxz`.

Runtime assignment of the last two tiles in a 4x1 world to a second area makes
`0x0020` grow from 19 to 35 bytes and defines dense area appearance IDs 1 and
2. Its body is
`000000000000000001000000ffffffff00020000000000010000000100000002000000`.
ABAB and ABCD area patterns resolve the boundary. `0x0020` begins with the
same literal/repeat operation grammar, but literals are dense area instance
IDs rather than appearance IDs and there is no ten-byte turf header. Operations
are consumed until `maxx*maxy*maxz` tiles are produced. A `u16le` mapping count
then precedes fixed eight-byte records `{instance_id:u32le,
appearance_id:u32le}`. ABAB maps instances `[0,1,0,1]` to appearances 1/2;
AABB compresses `[0,0,1,1]`; ABCD maps instances 0--3 to appearances 1--4.
Typed area composition decoding/encoding validates tile count, repeat legality,
mapping count, and exact trailing length.

The pinned 516.1687 receiver's operation loop has exactly two branches at this
level: an ordinary `u32le` literal and the `0xffffffff` escape followed by one
byte. No second escape opcode or zero-count terminator is present. The byte is
an additional-count-minus-one value, so every encoded repeat adds 1 through
256 copies. For `0x0061`, the fixed ten-byte header supplies the first turf
appearance before the operation stream; for `0x0020`, the first literal is
itself an operation and denotes a dense area-instance ID. Stateful application
now expands both families to exactly `maxx*maxy*maxz`, rejects overflow,
repeat-before-first, missing/duplicate area mappings, and commits only after
the complete stream validates.

## Screen, client images, and animation

Scheduled client-visible feature probes identify new outer packet types.
`0x0076` updates `client.screen`; byte 0 distinguishes observed operations and
byte 1 is a cumulative end offset. A two-object addition batches two records
with endpoints 14 and 28; removals are 9-byte records. A bounded batch decoder
validates every cumulative boundary.
Addition data is a fixed 12 bytes: control `u16be` (observed 2), screen index
`u32le`, atom reference `u16le`, and appearance ID `u32le`. Four sequential
adds increment screen index 0--3, reference 2--5, and use their defined
appearance IDs 4/6/7/8.

`screen_loc` itself is a NUL-terminated string at icon-core offset 33. CENTER,
NORTH, grid `1,1`, pixel-offset `1:5,2:-4`, range `1,1 to 2,2`, and named map
`map1:1,1` forms are transmitted byte-for-byte, followed by a second terminator.
A bounded decoder returns the exact string rather than interpreting BYOND's
screen-location expression language.
The screen appearance carries its `screen_loc` string (`CENTER`) in `0x0026`.

`client.images += image(...)` first defines appearance ID 7, then sends
15-byte `0x0033`: image handle `u32le` at offset 0, appearance ID `u32le` at
4, and seven retained bytes. Removal is four-byte `0x0034` containing the same
image handle. Sequential object- and mob-located images used handles 0 and 1,
and their removals repeated 0 and 1, correcting the earlier owner-reference
label. The final seven bytes decode losslessly as selector `u8`, value `u32le`,
and reserved `u16le`. Turf-located images use selector 7 and a linear turf
index value (13 for `(4,3)` in 5x5; 5 for `(3,2)` in 3x3). Object- and
mob-located probes instead used selectors 1 and 2 with value zero; the selector
meaning and its relationship to atom references remain deliberately uninterpreted. Image
direction/layer/plane/color remain in its preceding appearance description.
These four frames are now retained directly in
`captures/headless-client-images-516.1687/capture.headless.json.txt` from a
hidden official daemon and synthetic initialized client; conformance replays
and re-encodes both add/remove pairs byte-for-byte.

The client-visible state tracker now treats `0x0076` operation 2 as the proven
12-byte addition and operation 1 as the proven seven-byte removal body. The
removal's leading `u32le` is the screen index; its final three bytes are the
capture-invariant trailer `00 01 00`. The pinned receiver audit found only the
operation-1 removal and operation-2 addition branches; `ScreenOperation`
exposes those names and retains other raw values as `Unknown`. No defensible
internal split or atom-reference meaning was recovered for the trailer, so the
state tracker validates it as one target-profile constant. Batches are applied
transactionally, reject duplicate additions and unknown removals, and preserve
other screen indices. Additions also require their atom reference and
appearance ID to have been registered with the per-client visual tracker;
failed ownership checks leave the entire batch unchanged. For `0x0033`, selectors 1, 2, and 7 are named Object,
Mob, and Turf respectively; unknown selectors remain lossless. Object/Mob
captures require value zero, Turf values are bounded linear tile indices, and
the trailing `u16le` is zero in every proven form. Image handles must be added
once and removed once, and an image cannot reference an appearance that has not
already been registered for that client. Complex `screen_loc` expressions remain exact strings:
the receiver passes CENTER, NORTH, grid, pixel-offset, range, and named-map
forms through the same NUL-terminated control-target path rather than distinct
0x0076 opcodes.

`ClientImageLocationTarget` now makes the namespace boundary explicit:
selectors 1 and 2 are `ImplicitObject` and `ImplicitMob` only when their value
is zero, while selector 7 is `TurfIndex(value)`. The zero is not exposed as an
atom reference, because neither receiver data flow nor the retained lifetimes
link it to the `u16le` atom-reference namespace. Canonical `0x0033` decoding
requires exactly 15 bytes, and canonical encoding rejects nonzero Object/Mob
values, nonzero reserved words, and non-seven-byte location bodies. Unknown
selectors remain lossless but still obey the proven zero reserved trailer.

`ConnectionProtocolState` derives visual atom ownership directly from its
authoritative `0x0008` lifecycle state. Successful ordinary creation and
bootstrap initialization introduce references, removal revokes them, and a
later creation may reuse the same reference. Lifecycle decoding and world-state
application finish before this synchronization, so a rejected lifecycle packet
leaves visual ownership unchanged and callers need no separate registration.

`animate()` defines the target appearance, then uses `0x00f0`. Its 38-byte
start record has atom reference `u16le` at 5, active byte 12, from/to appearance
IDs at 14/18, duration `f32le` at 22, loop count `u32le` at 26, easing byte at
30, flags byte at 31, and sequence `u32le` at 32. Alpha time20, pixel
time15/EASE_IN(0x40), EASE_OUT(0x80), combined EASE_IN|EASE_OUT(0xc0), and
transform time10/loop2 verify these independently. `ANIMATION_PARALLEL` (flags
byte 4) produced a 66-byte form: the ordinary step plus a bounded 28-byte
continuation containing from/to IDs, duration, loop, easing, flags, sequence,
chain index, and a zero reserved word. `ANIMATION_END_NOW` immediately emitted
the 14-byte completion with the same reference and active=0. Eye and perspective changes reuse `0x0007` world-update
forms; `see_invisible=20` emits a 14-byte `0x0007` containing literal 20;
changing view emits `0x003e`, refreshed turf/area streams, and window updates.

The easing byte is exposed as orthogonal `EASE_IN=0x40` and
`EASE_OUT=0x80` bits plus the target DM language's low-six-bit modes:
linear, sine, circular, cubic, bounce, elastic, back, quadratic, and jump.
Other values remain lossless unknown modes. The target language's five
low-byte animation controls are exposed by name: `END_NOW=0x01`,
`LINEAR_TRANSFORM=0x02`, `PARALLEL=0x04`, `SLICE=0x08`, and
`END_LOOP=0x10`. Of these, retained traffic directly proves PARALLEL in an
active record and END_NOW's distinct 14-byte completion behavior; the other
three names come from the pinned language constants rather than controlled
wire differentials. Bits `0x20`, `0x40`, and `0x80` remain lossless unknown
flags. `RELATIVE=0x100` and `CONTINUE=0x200` cannot fit the observed byte;
headless differentials prove that they alter the 58/78-byte serial-chain
topology instead. The API exposes those exact target language values as
`DM_ANIMATION_RELATIVE`/`DM_ANIMATION_CONTINUE`, while
`AnimationExtendedControl::wire_mapping()` returns
`SerialContinuationTopology`. This prevents callers from silently
truncating either value into the `u8` field.
`AnimationFlags::try_from_dm_flags()` enforces that boundary for construction:
RELATIVE and CONTINUE return an explicit context-required error, while other
high bits remain rejected. `AnimationFlags::evidence()` separately reports the retained-capture
bits (END_NOW/PARALLEL), byte-sized target-language names without isolated
differentials (LINEAR_TRANSFORM/SLICE/END_LOOP), and genuinely unknown bits.

A GUI-free headless differential retained in
`official-516.1687-sound-animation-high-flags.evidence.json.txt` now proves that the high DM
controls are not truncated into the base flag byte. RELATIVE emitted the normal
38-byte active record. A following CONTINUE emitted 58 bytes, appending one
20-byte serial step; the subsequent RELATIVE|CONTINUE emitted 78 bytes with two
such steps. Each step contains from/to appearance IDs, duration, loop count,
and four lossless trailer bytes. `SerialAnimationContinuation` represents the
observed one- and two-step forms exactly; `try_from_steps()` constructs those
forms from typed fields and rejects other counts or invalid durations. The state tracker counts and
validates finite durations without assigning meanings to the trailers. This is
evidence for chain materialization rather than flag-byte truncation.
A per-reference tracker validates finite nonnegative durations, nondecreasing
sequence numbers, the continuation flag, nonzero chain index, and its zero
reserved trailer. Active packets start or replace the tracked sequence, the
66-byte form records its chain depth, and a 14-byte completion clears only
that reference. Failed or stale updates leave the prior sequence intact.

The canonical continuation encoder enforces those same proven construction
invariants before emitting bytes: finite nonnegative duration, the parallel
flag, nonzero chain index, and the zero reserved word. Other flag bits and
easing base modes remain lossless because the pinned trace does not name them.
Structural decoding remains lossless so malformed peer traffic can still be
diagnosed before state application.

## Maptext, render strings, visibility, and filters

A scheduled headless effects probe produced a fresh `0x0026` followed by the
ordinary 22-byte appearance reassignment for every appearance mutation.
`maptext="probe"` inserts the exact NUL-terminated UTF-8 text near the start of
the icon core; subsequent width 96 and height 48 probes preserve that string
and expose the literal `60 00` and `30 00` words. `mouse_opacity=0` changes the
optional encoding without adding a new outer packet type.

`render_source="probe-source"` and `render_target="*probe-target"` append the
two exact NUL-terminated strings in that order. The observed optional prefix is
`80 10 00 00`; with filters present it becomes `80 18 00 00`, and filter data
is inserted immediately before the render strings. An outline filter carries
the literal size 2 and RGB `12 34 56`; blur size 3 contains `00 00 40 40`; a
two-filter blur/drop-shadow form starts with count 2 and contains the literal
drop-shadow RGB `ab cd ef`, x `00 00 00 40`, and y `00 00 80 bf`. These are
retained as golden boundaries; filter opcodes and their mixed integer/float
fields are not named until more single-field probes disambiguate them.

The isolated follow-up resolves the common filter block header. With no other
optional effects, the icon core's filter block at offset 34 begins
`80 08 00 00`, then a
filter count byte and filter type byte. Single-filter captures identify type 1
as blur (69-byte full appearance), type 2 as outline (75 bytes), type 3 as
drop-shadow (85 bytes), and type 9 as color-matrix (150 bytes). A bounded
header decoder and lossless encoder retain the remaining record bytes. Outline
size changes are the expected `f32le` 1.0 to 3.0 and its RGB changes in place;
blur size is likewise `f32le`. Drop-shadow size, RGB, x, and y each changed in
place across one-variable probes. The color string is expanded into a matrix,
so its matrix coefficients remain opaque pending direct matrix probes.

Receiver tracing provides lengths for parameter-mask bits `0x0001..0x0040`
and `0x0100..0x4000`; `0x0080` is the extended-mask marker. The sequence
decoder rejects any other parameter bit because its byte length is unknown and
accepting it would make the next record boundary speculative. Traced bits stay
losslessly framed even when their DM-level parameter name remains unresolved.

Non-empty maptext has a stable bounded form at icon-core offset 2: UTF-8 text,
NUL, width `u16le`, height `u16le`. Text `A` versus `ABCD` changes only record
length; width 80 is `50 00` and height 40 is `28 00`. A typed decoder covers
this proven non-empty form. `mouse_opacity=1` adds value marker `10` where the
earlier zero probe used `30`; restoring default 2 removes the mutation packet.
That marker is documented but not typed until a probe separates it from the
adjacent conditional mask.

Strict single-record decoders now cover the proven layouts. Blur has a 10-byte
record and outline a 16-byte record. Drop-shadow is 26 bytes: common five-byte
prefix, parameter mask, size `f32le`, RGB, alpha, x/y `f32le`, and a trailing
zero `u32le`; changing size 3 to 6, x 1 to -2, y 2 to 5, and RGB independently
preserves every boundary. Color-matrix type 9 is 91 bytes: common five-byte
prefix, retained six-byte parameter prefix, and exactly twenty `f32le` matrix
entries.

The captured blur-plus-drop-shadow block proves concatenation. Its count is 2;
the first type byte and ten-byte blur record are followed immediately by type
3 and the 26-byte shadow record. A strict 43-byte pair decoder reproduces blur
size 3 and shadow size 4, RGB `ab cd ef`, x 2, and y -1. The block mask is
`80 18 00 00` in this appearance because render strings follow the filter
records; parsing intentionally stops before those strings.

A GUI-free filter-type matrix against hidden stock DreamDaemon 516.1687 maps
the complete set of type identifiers emitted by the tested producer: blur 1,
outline 2, drop-shadow 3, layer 4, wave 5, ripple 6, alpha 7, displacement
(`type="displace"`) 8, color 9, radial-blur 10, angular-blur 11, rays 12,
gaussian-blur 13, and bloom 14. Each filter was assigned alone at a five-tick
interval; the full decrypted `0x0026` frames are retained in
`headless-filter-type-matrix-516.1687/capture.headless.txt`. The candidate
`motion_blur` compiled but produced no appearance mutation or frame, so it is
not assigned an invented opcode. The enum maps all observed IDs while unknown
bytes remain lossless for forward compatibility. This default-value matrix
does not by itself prove producer-side numeric clamping ranges.

A second headless constraint matrix supplies representative producer policy.
Blur `size` and wave `size`/`offset` serialize negative values, zero, and
`1.0e20` losslessly as finite `f32le`; DreamDaemon does not clamp those tested
floats. Outline and wave `flags` clamp negative DM input to `0` and
`2147483647` to `65535`, then serialize the result as `u16le`. The wave
`0x003d` mask is therefore admitted by numeric-safety validation when its four
float slots are not NaN. Supplying the tested size/offset/repeat/flags set to a
ripple filter produced no mutation even for all-zero values, so that negative
result is not generalized into a range rule. Exact frames are retained under
`headless-filter-constraints-516.1687`.

Compiler and headless follow-up closes the non-finite question. The target
compiler rejects literal division by zero, `sqrt(-1)`, and `log(-1)`, but
accepts `1e999` and `1e999-1e999`. A blur size of `1e999` is emitted as
positive infinity (`00 00 80 7f`); assigning the NaN-producing subtraction
creates no new appearance or `0x0026`. Validators therefore accept infinity
as producer-representable but reject NaN. Remaining enum-name/domain questions
do not affect framing: their values are already bounded and losslessly retained.

Filter parameter animation does not introduce a filter-specific outer packet
or handle. Animating blur size 1 to 5 first defines appearance 7 from appearance
6, sends the ordinary `0x0008` appearance reassignment, then a standard
38-byte `0x00f0` for atom reference 2 with from/to IDs 6/7, duration 12,
EASE_IN `0x40`, and sequence 1. Animating the second outline's size and color
likewise transitions appearances 8/9 with duration 10 and sequence 2. Both use
the existing animation decoder byte-for-byte and finish with its 14-byte
inactive record. Adding the outline grows filter count 1 to 2 in `0x0026`;
clearing the list reassigns the original filter-free appearance ID 4 rather
than defining a duplicate. The tested list swap/cut produced no separate new
packet family, so filter identity should remain appearance-scoped in the model.

Adding and removing an object through `vis_contents` emits `0x0008` lifecycle
forms rather than a new appearance packet. The add is 78 bytes and removal 26
bytes in this fixture. This establishes the transport family, but reference
roles inside those records remain conservative.

## Appearance property differential

A headless 1x1 turf probe simultaneously set direction east, layer 7.5, plane
3, pixel offset `(5,-4)`, color `#123456`, alpha 127, invisibility 9, and
opacity. Its appearance record grew from 35 to 53 bytes. The tail contains
unambiguous literal encodings `00 00 f0 40` (7.5 as `f32le`), `09`, `05 00`,
`fc ff`, `12 34 56`, `7f`, and `03 00`. This proves the record is conditional
or flagged rather than a fixed struct. Property values are preserved as a
golden vector, but offsets are not promoted to a semantic codec until
single-property probes identify the presence flags and exact ordering.

Correlating that vector with the recovered static read order now promotes four
slots. Mask `0x0004` is invisibility (`u8`); `0x0008` is signed `i16le`
`pixel_x`, `pixel_y`, `pixel_w`, and `pixel_z`; `0x0040` is RGB plus alpha as
four wire-order bytes; and `0x0200` is signed `plane:i16le`. The combined
probe's `0x02cc` mask therefore decodes exactly as invisibility 9, pixels
`(5,-4,0,0)`, color `#123456`, alpha 127, and plane 3. Typed semantic accessors
and a pixel-position constructor reproduce these bytes; other bits remain raw.

A layer-only probe keeps the default-length record and changes its trailing
layer float from the turf default 2.0 to `00 00 f0 40` (7.5). Layer therefore
has a stable `f32le` slot; the combined probe grows because of other optional
non-default properties.

One-property object probes resolve a stable 36-byte appearance core. Within
the post-name appearance data: byte 0 is a stable type/name discriminator;
`u16le` icon width/height are offsets 3/5 (32x32 without an explicit icon);
direction is byte 11; a `u32le` flag word is offset 12; layer is `f32le` at
offset 31; optional fields begin at offset 36. Default object flags are 0x04.
Density changes them to 0x06 and opacity to 0x05. Static
`DungBuilder::GetMapPopDensity` and `GetMapPopOpacity` independently test bits
`0x0002` and `0x0001`, so the typed core exposes those predicates.
`GetMapPopLighting` extracts `(flags >> 3) & 7`; this matches the
luminosity-3 probe's flags `0x1c`. Female gender changes the flags to `0x84`;
bit `0x0080` is exposed as the specifically observed female marker while other
gender encodings remain unresolved. `DungClient::GetCidMouseOpacity` extracts
stored bits 12--13 and returns `(stored + 1) & 3`, proving both the packed field
and its non-identity public-value mapping. Remaining flag bits stay raw.

Optional-property probes establish conditional suffixes but not yet every tag:
transform adds a two-byte marker plus six `f32le` matrix values; color/alpha
adds marker `00 40`, RGB bytes, then alpha; positioning changes the core layer
to 7.5 and adds a suffix containing plane 4 and offsets 5/-4; blend mode and
luminosity likewise append their values. A typed core decoder exposes only the
fixed, independently verified fields and preserves the entire optional suffix.

Static client data flow identifies optional byte `0x0002` as luminosity: the
full-core path derives the same destination byte from raw flag bits 3--5 and
the optional path overwrites that destination. Optional byte `0x0100` is blend
mode: its destination is conditionally copied into the renderer's blend slot,
matching the named builder getter. Both are exposed semantically. Byte
`0x0001` is `infra_luminosity`: the client stores it at MapIcon `+0x37`,
propagates the maximum value through overlay/underlay traversal, and uses the
signed value as a tile-distance visibility radius. Mouse opacity is represented
by packed core flag bits 12--13 rather than an optional-mask byte. Maptext remains typed in
its earlier core section rather than being mislabeled as an optional bit;
render source/target are the proven two NUL strings at `0x1000`.

Dynamic two-state icon probes correct the prefix boundary: after the appearance
name are five icon-reference bytes, then a NUL-terminated icon_state, then the
36-byte core. No-icon appearances simply have an empty state. Generated states
`red` and `blue` round-trip as UTF-8; the dynamic icon uses an all-zero five-byte
reference. A bounded decoder exposes reference and state without guessing the
eventual static-resource layout.

For icon-bearing appearances, post-layer optional data has a variable presence
mask at icon-core offset 34. Proven bits are transform `0x0020`, color/alpha
`0x0040`, and extended encoding `0x0080`; these combine as
`0x02e0` in the file-backed fixture. The low mask byte is at 34; when its
extension bit `0x80` is set, the client rewinds and reads a full `u32le` mask.
Six contiguous `f32le` matrix values follow bit `0x0020`. Independent scale `[2,0,0,0,2,0]`,
translation `[1,0,5,0,1,-4]`, and rotation `[0,-1,0,1,0,0]` probes reproduce
their DM matrix values exactly; a bounded decoder handles both mask forms.
The public decoder now treats a mask without low-byte bit `0x80` as a one-byte
mask; the following byte belongs to the first optional value and must not be
folded into the mask. A low byte carrying `0x80` requires and consumes the
full four-byte mask. Truncated extended masks are rejected. Static tracing
establishes the subsequent bit read order: `0x0001`, `0x0002`, `0x0004` (one
byte each), `0x0008` (four `u16le`), `0x0010` (`u32le`), `0x0020` (six
`u32le`), `0x0040` (`u32le`), `0x0100` (`u8`), `0x0200` (`u16le`), `0x0400`
(twenty `u32le`), `0x0800` (type-dependent filter list), `0x1000` (two NUL
strings), `0x2000` (`u16le`), `0x4000` (`u32le`), and `0x8000` (two `u16le`).
A bounded lossless decoder and encoder expose fixed records in this order.
The filter sequence is also bounded, allowing render strings and later fields
to be decoded after it.

The last static branches further establish destination behavior. `0x4000` is
ORed into the high dword of the client's 64-bit appearance-flags field and is
exposed as extended appearance flags. `0x8000` populates the adjacent signed
MapIcon words used as `maptext_width` and `maptext_height`; it is exposed as a
signed maptext-size pair. `0x2000` populates MapIcon word `+0x48`, defaults to
zero, and is copied with the appearance's movement/render state. Its position
and width match the `pixel_step_size` appearance property, while the distinct
floating movement field below is `glide_size`; it is exposed as
`pixel_step_size:u16le`.

Numeric slot `0x0010` is stored as a float at MapIcon `+0x58` (a direct
`u32le` float in 516.1687; older protocol gates widen an integer read). The
animation API places `glide_size` immediately after layer, and the client keeps
this value adjacent to the separately decoded core layer at MapIcon `+0x5c`;
render/movement paths compare and propagate it as a float. It is therefore
exposed as `glide_size:f32le`. No other fixed optional branches remain
structurally unparsed: `0x0400` is the color matrix, `0x0800` filters, and
`0x1000` the two render strings.

The named `GetMapPopAppearanceFlags` getter extracts 12 bits starting at packed
flag bit 21. Consequently appearance flag bit 11 (`TILE_MOVER`) lands at bit 0
of the high dword carried by optional `0x4000`. The extended-flags wrapper
exposes that single statically named bit and preserves every other high bit;
their packed roles are not guessed.

The pinned filter routine at `0x10047fc0` does not branch on filter type while
decoding and imposes no type-specific value-domain checks. The sequence begins
with `count:u8`. Each record is `type:u8 | alpha:u8 | identity:u32le |
parameter-mask | parameters`. Like the outer appearance mask, the parameter
mask is one byte when bit `0x80` is clear and a rewound `u32le` when set; the
client removes marker bit `0x80` before testing parameters. Parameter reads are
in bit order: `0x0001`, `0x0002`, `0x0004`, `0x0008`, `0x0010` (`u32le`
each), `0x0020` (`u16le`), `0x0040` (`u32le`), `0x0100` (`u32le`), `0x0200`
(NUL string), `0x0400` (twenty `u32le`), `0x0800` and `0x1000` (`u32le`
each), `0x2000` (`u8`), and `0x4000` (`present:u8`, followed by six `u32le`
when nonzero). The generic sequence decoder preserves common, mask,
parameter, and complete encoded slices for every filter type. It rejects
truncated masks, strings, matrices, and conditional blocks. Retained blur,
outline, drop-shadow, color-matrix, and blur/shadow-pair fixtures prove exact
record boundaries and round trips. Receiver destinations, corroborated by the
pinned embedded `dm_filter` declaration, identify the mask bits respectively
as `size`, `color`, `x`, `y`, `offset`, `flags`, `repeat`, `icon`,
`render_source`, color matrix, `falloff`, `radius`, `space`, and transform.
These are shared `FilterBase` slots; a type may use only a subset. Their proven
type/mask pairs are blur
`1/0x0001`, outline `2/0x0023`, drop-shadow `3/0x001f`, wave `5/0x003d`, and
color matrix `9/0x0420`; specialized semantic decoders reject contradictory
masks even when the byte length happens to match. All fourteen emitted type
identifiers are mapped. Remaining producer enum domains stay lossless. The receiver parser itself accepts the shared slots
without clamping or rejecting them, so no client-side range validator is
inferred.

The generic layout is exposed as
`APPEARANCE_FILTER_PARAMETER_LAYOUT_516_1687`, with explicit `u32le`, `u16le`,
NUL-string, twenty-word matrix, byte, and optional-six-word wire types plus the
shared `FilterBase` semantic name. This does not claim every type uses every
slot.
For the four exact retained type/mask pairs, the opt-in production validator
`validate_known_filter_numeric_safety` rejects non-finite `f32` size/offset or
matrix entries before server-side use. It accepts infinity, which stock
DreamDaemon emits from overflow literals, but rejects NaN, which the stock
filter producer discards. The validator does not invent positivity or enum
ranges. The structural decoder still round-trips NaN/infinity and unknown types/masks losslessly for diagnostics;
unknown pairs return `UnresolvedTypeOrMask` rather than being misvalidated with
another filter's semantics.

Overlays and underlays are earlier variable lists, not bits in that mask.
Overlay count is `u16le` at core offset 25 followed by `u32le` appearance IDs
at 27; one/two-overlay probes yield `[8]` and `[8,10]`. With no overlays,
underlay count is at 27 and IDs begin at 29; the one-underlay probe yields
`[8]`. Strict decoders validate list-derived core lengths. Each child
appearance is defined by its own `0x0026` before the parent references it.

The `two_icon_probe` fixture was intended to compare two distinct file-backed
DMIs in deliberately reversed order, but an offline archive audit found that
`probe-icon.dmi` and `probe-icon2.dmi` are byte-identical (SHA-256
`931fd63448faebd37a247fcd73ea258311cb1d4e640955f1d2ea27a4ea9303ff`).
Both `.rsc` records consequently have compiler resource id `0x1aa01630` and
length 182. That fixture therefore proves only that different paths to the
same content are deduplicated; it does **not** disprove a content/resource id
inside the five-byte field.

Static tracing of the pinned `byondcore.dll` client receive table maps packet
`0x0026` to handler `0x1003f2c0`, which calls the appearance reader at
`0x10046620`. That reader consumes two consecutive strings (name and
description), then a four-byte integer into the appearance's icon-resource
slot, then icon_state. It treats `0xffff` as the absent-resource sentinel.
Together with the sole advertised `.rsc` entry and index-zero icon appearance,
this identifies the integer as an ordered session resource-table index rather
than a compiler/transformed resource id.

The production `AppearanceDescription` codec now represents that complete
envelope directly: appearance id, name, description, resource-table index,
icon state, and bounded core data. Decoding validates the core tail and requires
the optional/filter grammar to consume it exactly. Encoding rejects interior
NULs and malformed or internally inconsistent core data before rebuilding the
wire envelope; the former six-byte/raw-tail compatibility shape has been
removed. Packet dispatch and world-state registration use this strict semantic
decoder, so malformed `0x0026` packets can no longer enter as typed appearances.

The later hidden `distinct_dmi_order_ab` / `distinct_dmi_order_ba` captures
complete that stronger differential with two byte-distinct DMIs. Reversing the
source order reverses the compiler ids, `0x00fe` registration order, and the
corresponding zero/nonzero `0x0026` resource-table indexes together. The
`distinct_dmi_order.rs` protocol regression checks both directions, while the
server AB/BA end-to-end regression verifies transformed resource serving and
appearance ordering. Appearance-to-resource association is therefore complete
for the target and is no longer an evidence blocker.

## Post-initialization updates

The synthetic client can linger after `0x0018`, allowing scheduled server-side
mutations without client input. A controlled 3x1 probe produced:

- moving the mob from x=1 to x=2: `0x0007`, 60 bytes, beginning `03 01`;
- changing mob name and layer: new `0x0026` appearance ID 6, then `0x0007`,
  22 bytes, beginning `01` and containing ID 6;
- creating an object: new `0x0026` appearance ID 4, then `0x0008`, 65 bytes;
- deleting that object: `0x0008`, 18 bytes;
- moving the mob from x=2 to x=3: `0x0007`, 60 bytes, beginning `03 02`, then
  `0x006a`, 15 bytes.

The two 60-byte spatial updates differ only at offsets 1, 23, and 35; each is
1 for x=2 and 2 for x=3. These three fields therefore repeat destination x
minus one in this fixture. `0x0007` is a family of world/map
updates, not initialization alone: observed leading forms are `e7` for
initialization, `01` for appearance reassignment, and `03` for spatial change.
`0x0008` carries atom creation/deletion lifecycle records. These forms are
classified conservatively and protected by golden vectors; inner fields remain
opaque pending y/z and multi-atom probes.

The pinned spatial branch and the independent X/Y matrix distinguish
discriminator `0x03` as the horizontal-axis update and `0x05` as the
vertical-axis update. `MapUpdatePayload::changed_axis()` exposes this selection;
both exact 60/77-byte records continue to validate and retain replicas of both
coordinates. No additional accepted post-initialization discriminator was
recovered from the pinned branch. A later hidden, synthetic-client-only matrix
retained the exact 12-byte detach and 105-byte reinsertion bodies. They are now
distinct bounded variants and round-trip byte-for-byte. Detach clears the
implicit map position; reinsertion records the transition without guessing its
still-unresolved inner fields.

A later 3x3x2 matrix independently moved `(1,1,1)` to `(2,1,1)` and then
`(2,2,1)`. The two 60-byte bodies prove `u16le` x-minus-one is duplicated at
offsets 23 and 35, while y-minus-one is duplicated at offsets 25 and 37. A
bounded decoder exposes only these validated replicas. Crossing to z=2 causes
a larger viewport transition (`0x0008` plus shorter `0x0007` forms), so z is
not part of this 60-byte form.

Stateful decoding treats the target of post-initialization `0x0007` forms as
connection-implicit. The 60-byte spatial and 77-byte spatial+appearance forms
provide proven zero-based X/Y replicas but no stable explicit atom reference;
they update separate implicit-map position/appearance state rather than the
`0x0008` atom table. Coordinates must be within negotiated maxx/maxy, and
appearance-changing forms require an earlier `0x0026`. The 22-byte form's wire
reference is exposed in `MapStateDelta` but is not promoted to an atom identity.
Validation precedes mutation; unknown forms preserve their discriminator
without changing implied mob state, and the last typed delta is accessible to
world/server consumers.

Setting `loc=null` emits a 12-byte zero-heavy `0x0007`; reinserting the mob
emits `0x0008`, a 105-byte `0x0007`, and `0x006a`. Creating two distinct object
types allocates appearance IDs 6 and 7, then batches both creations in one
118-byte `0x0008`; deleting both batches into a 24-byte `0x0008`. Thus `0x0008`
supports batched lifecycle operations rather than one packet per atom.

The same matrix created, moved, and deleted an NPC. Its 65/34/18-byte bodies
use the validated creation/spatial/removal grammar but arrive under `0x0007`;
ordinary objects in the same session use `0x0008`. Adding and removing an
ordinary object through `vis_contents` emits exact 25/20-byte `0x0007` forms.
Only the observed add/remove distinction is exposed because their ownership
fields remain unresolved. The authoritative stage-correlated bytes are in
`captures/official-516.1687-map-lifecycle-headless-matrix.evidence.json.txt`.

A follow-up single-field matrix maps the 105-byte form more precisely.
Zero-based X is replicated as `u16le` at offsets 1, 27, and 49; zero-based Y
at offsets 5, 29, and 51. Direction is byte 73, and the registered appearance
ID is `u32le` at offset 81. The decoder validates all coordinate replicas;
stateful application bounds coordinates and requires the appearance
registration transactionally. Density alone produced no byte change. Opacity
selected a new appearance and also changed byte 11, which remains unnamed.
Focused matrices resolve three source classes for destination-container
relocation: `67` plus 57 bytes means detached-to-container, `07` plus 53 bytes
means turf-to-container, and `07` plus 47 bytes means container-to-container.
These are source transitions rather than an unexplained aggregation trailer.
Container forms repeat X at
offsets 1/32 and Y at 5/34, and carry the destination atom slot at offset 11.
The retained nested container-to-container vector independently changes the
previous container and carries that source lifecycle slot as `u32le` at offset
17 in the 47-byte form. The 53/57-byte turf/detached forms do not expose a
source container slot there. Encoding checks the typed source slot against the
raw 47-byte record, and established `Container` state requires it to equal the
current container slot before committing the destination transition.
The turf form repeats X at 1/27/39 and Y at 5/29/41, with direction at 63 and
appearance ID at 71. Stateful application validates coordinates, container
slot ownership, and appearance dependencies transactionally. Exact vectors are
retained in
`captures/official-516.1687-reinsertion-single-field-matrix.evidence.json.txt`.
The focused container matrix is in
`captures/official-516.1687-container-relocation-matrix.evidence.json.txt`.
The separated detach timing vectors are in
`captures/official-516.1687-detached-container-matrix.evidence.json.txt`.

The state model preserves the source-class transition instead of treating all
three forms as an undifferentiated coordinate update. Its connection-implicit
location is `Unknown`, `Turf`, `Detached`, or `Container { slot,
container_xy }`. Unknown permits the first retained update because a client may
join after the source was established outside the retained slice. Thereafter,
57-byte detached, 53-byte turf, and 47-byte container forms must agree with the
current source class before committing. A mismatch leaves location and the last
accepted delta unchanged. Reinsertion/turf relocation establishes `Turf`, the
12-byte detach establishes `Detached`, and successful destination-container
traffic establishes `Container`.

The X/Y replicas in a container form are the destination container's map
coordinates, not a distinct child coordinate. `implicit_map_position()`
retains that effective map position, while `implicit_map_location()` exposes
the precise containment class and slot. This supports nested/container-to-
container runtime ordering without inventing unnamed child IDs or interpreting
the remaining trailer words.

The receiver has no outer count of relocation operations: each
47/53/57/95/105-byte payload updates one connection-implicit target, and
concatenating two complete payloads is not a relocation batch. A deeper trace,
however, proves that the shared body contains counted reference sections. Thus
the legacy `MAP_RELOCATION_GRAMMAR_BOUNDARY_516_1687.has_record_count = false`
describes only the absent *outer operation* count and must not be read as “no
counts occur inside the payload.” The completion manifest records this
distinction explicitly. Remaining values stay lossless where downstream
semantics are not independently identified.

An instruction-by-instruction pass over the pinned `0x0007` receiver at
`0x10048890` corrects one important terminology point: byte zero is a bit mask,
not a relocation opcode. At `0x10048937..0x100489c6`, bits `0x01`, `0x02`, and
`0x04` respectively reset a global `u16` and read two pairs of `u16` values.
At `0x10048dc6..0x10048e71`, bits `0x08` and `0x10` advance exactly two bytes
each, bit `0x20` reads one byte into client state offset `+0x21c`, and bit
`0x40` invokes generic-value decoder `0x10046320`. Its 42-entry type switch,
recursive list branch at `0x1004653f`, and two-word result identify an internal
generic value, although the DM property receiving this particular value is not
named. Bit `0x80` reads a second mask and
dispatches its optional fields at `0x10048e7c` onward. The 47/53-byte forms use
mask `0x07`; the 57-byte form uses `0x67`, adding the client-state byte and
generic value. `MapUpdateHeaderFlags` exposes these proven controls and the
direct fixed-width contribution without inventing DM-facing names.

The secondary mask is exhaustively bounded for the target receiver. Bits
`0x01` and `0x02` each read one byte into client offsets `+0x221/+0x222`;
`0x04` reads a four-byte word into `+0x21c`; `0x08` reads four `u16` view-state
words; `0x10` reads a two-`u16` origin pair; `0x20` reads four `u16` delta
words; and `0x40` reads four `u16` pixel-bound words and derives pixel extents.
No branch tests secondary bit `0x80` before the next counted section. These
target widths total at most 34 bytes and are exposed by
`MapUpdateExtendedFlags::payload_width_516_1687`.

The generic-value helper cannot reuse the C-to-S `ClientTypedValue` codec. Its
tag range is 1 through 42, it recursively decodes a `u16`-counted list at
`0x1004653f`, and it returns an internal eight-byte IValue. The caller commits
that value to globals `0x1041ad74/0x1041ad78` only at
`0x1004a49c..0x1004a4b6`; later map/rendering paths consume it, including a
special branch for internal type `0x0c`. The exact DM property name remains
unproven, so `MAP_UPDATE_GENERIC_VALUE_EVIDENCE_516_1687` records the grammar
boundary and prevents accidental five-tag decoding.

The complete target switch is now represented by `MapInternalValue`. Only
wire tags `1`, `2`, `3`, `4`, `6`, `12`, `15`, and `42` have bodies. Tags
`1..4` combine target-width context references with their statically observed
`u32` fields, tag `6` is a NUL-terminated byte string, tag `12` is a `u32`, tag
`15` is a recursive `u16`-counted value list, and tag `42` carries `f32` bits.
Every other byte value—including zero, unused values inside 1..42, and values
above 42—takes the default switch branch and consumes no body. The symmetric
encoder preserves those reserved tags exactly. Codec context independently
bounds reference width, recursion depth, and each list count; compact
references reject values above `u16::MAX`.

`MapInternalValueState` models the receiver's delayed global commit with an
owned value. Packet integration must decode into temporary state and call
`commit` only after the remaining shared prefix and counted sections validate,
matching the late assignment at `0x1004a49c`.

`MapUpdatePrefix5161687` now provides that canonical shared-prefix boundary.
It conditionally decodes both coordinate pairs, the target's fixed 30-byte
common block, skip controls, client-state byte, internal value, and every
secondary-mask field, then returns the untouched counted-section remainder.
The retained `0x07` and `0x67` bodies end their prefixes at offsets 39 and 41
respectively. Its encoder requires every optional field to agree with its mask;
`MapUpdatePrefixState5161687::commit_validated` delays the global IValue update
until the caller has also accepted the counted tail.

Crucially, the receiver never branches on total payload length to select
“turf”, “detached”, or “container”. Those source names remain event-correlated
state-transition semantics; 47/53/57 are the resulting lengths after shared
flag/count-controlled parsing. This is also a hard evidence boundary: the
remaining bytes are values consumed by common nested/count readers, and no
instruction-level destination identifies them as an explicit child, source
object, or DM `loc`. They must remain lossless until a differential changes
one field or a downstream callee is closed.

No seventh `0x0008` record grammar is present in the retained vectors or the
offline receiver notes. Payloads that do not collide with one of the six exact
grammars remain bounded and lossless. Stateful application reports such a
payload as `AtomLifecycle::Unknown` and makes no atom/reference mutation;
malformed creation/removal prefixes and malformed exact-length known records
remain errors rather than being downgraded to unknown.
In particular, `01 00` is a shared known-family prefix: after the creation and
four fixed update lengths have been considered, another `01 00` length is
rejected. Allowing it through `Unknown` would permit raw re-encoding to bypass
the known-family validators. A different, unrecognized prefix remains
forward-compatible and state-neutral.
This boundary is machine-readable through
`ATOM_LIFECYCLE_FORMS_516_1687` and
`ADDITIONAL_ATOM_LIFECYCLE_GRAMMAR_EVIDENCE_516_1687`. The latter says only
that no additional pinned receiver branch was recovered; it is not a promise
about another BYOND version. Detach/reinsertion likewise exposes
`MAP_DETACH_REINSERT_GRAMMAR_EVIDENCE_516_1687 = CapturedExactBodies`; this is
not a claim that the reinsertion body's inner fields are decoded.

The global `0x0007` receiver/capture audit is recorded in
`map-receiver-completion-516.1687.json`. No outer multi-operation relocation
batch is present, but shared counted reference sections are. For the retained
extended-reference profile the 95-byte `0x07` tail begins at 39 and the 105-byte
`0x67` tail begins at 41; the first six record widths are 6/12/10/7/10/14.
Every retained 105-byte body has counts `0,1,1,1,1,1`. Retained 95-byte bodies
have either `0,0,0,0,0,0` or `3,0,0,0,1,0`. Nested containment remains a
sequence of single-target outer packets, not an outer concatenated batch.
Walking all ten sections gives full vectors `0,1,1,1,1,1,0,0,0,0` for the
105-byte profile, `3,0,0,0,1,0,0,0,1,0` for nonzero 95-byte profiles, and
`0,0,0,0,0,0,1,0,1,1` for the origin 95-byte profile. The first two end in
an optional state byte (with nine ignored padding bytes in the nonzero
95-byte form); the origin form's section-10 visual helper consumes through
EOF and therefore has no separate terminal byte.

This structure contradicts three older offset labels for the 95-byte form:
offset 39 is section-1 count (not an X replica), offset 41 falls inside its
first record when nonzero, offset 63 lies inside section 5, and the purported
appearance word at 71..75 crosses the section-5 boundary. Those former
`direction`/`appearance_id` scalar projections have been removed; the API now
exposes the canonical prefix and ten counted sections. The 105-byte
offset differentials do not cross the first-six boundaries, but their internal
record-field names still require downstream evidence.

A renewed trace pins the outer handlers themselves: `0x0007` dispatches to
`0x10048890` and `0x0008` to `0x1004a5c0`. Both begin with a flag byte rather
than an exhaustive opcode switch. The `0x0007` handler tests bits `0x01`,
`0x02`, and `0x04`; the latter two conditionally consume two-byte fields. This
explains captured leading values `01`, `03`, and `05`, but does not recover the
reinsertion inner field boundaries or justify inferred state from them.
The `0x0008` handler likewise tests low header bits, then reads separate counted
record sequences. A complete instruction audit finds ten one-byte-counted
sections, with the last two gated at protocol revisions `0x0200` and `0x0202`.
Bits `0x02` and `0x04` each add one `u16` header field. Section records use a
context-dependent reference reader and are therefore not safely reducible to a
single fixed record width. “Six forms” means six capture-backed complete
layouts, not proof that only six section combinations are accepted; unseen
section records remain bounded and state-neutral.

The removal subtype begins `01 01`, ends in a stable ten-byte trailer, and
grows by exactly six bytes per removed atom: 18 bytes for one removal and 24
for two. A bounded lossless codec now exposes the six-byte records without
guessing their internal reference fields.

Creation packets likewise have a proven linear boundary: prefix `01 00`, a
one-byte count, 53 opaque bytes per atom, and a stable nine-byte trailer. The
single-creation packet is 65 bytes and the mixed two-creation packet is 118.
A bounded codec validates this length/count relation while retaining records.

Single-creation coordinate/type probes resolve fields inside each 53-byte
record. A `u16le` atom reference repeats at offsets 4, 17, 28, 36, and 47;
zero-based x/y are `u16le` at offsets 6/8; direction is byte 30; appearance ID
is `u32le` at offset 38. Alpha objects created at `(1,1)`, `(2,1)`, `(2,2)`
changed only the reference replicas and those coordinate fields. A north-facing
beta at `(2,2)` changed direction 2 to 1 and appearance 4 to 6. The decoder
rejects records whose five reference replicas disagree.

The stateful decoder additionally bounds every typed ordinary creation,
movement, and combined movement/direction X/Y field against negotiated
`maxx`/`maxy` before converting it to one-based state. Out-of-world records are
rejected transactionally without inserting or partially mutating an atom.

An independently moved nonzero object reference resolves incremental forms.
The 34-byte object spatial record repeats its `u16le` reference at offsets 7
and 20 and stores zero-based x/y at offsets 9/11. The 22-byte appearance
reassignment stores reference at offset 10 and new `u32le` appearance ID at
offset 12. These same 22 bytes occur under `0x0007` for a mob and `0x0008` for
an object, so the body form is shared across outer packet types. Six-byte
deletion records are `slot:u32le, reference:u16le`; creation reference 2 is
subsequently removed by deletion record `00000000 0200`, directly correlating
the identifiers.

Three independent object direction changes resolve the 29-byte form. The
`u16le` reference repeats at offsets 9 and 17, direction is byte 11, and the
new `u32le` appearance ID is at offset 19. NORTH/EAST/WEST produced directions
1/4/8 and appearance IDs 6/7/8 respectively. Alpha, color, and name changes do
not introduce another update layout: each creates a new `0x0026` description
then uses the same 22-byte appearance reassignment (IDs 9, 10, 11).

A simultaneous move and direction change is coalesced into a distinct 51-byte
`0x0008` body and one new appearance. Three combined move+direction probes
resolve that form: reference is
`u16le` repeated at offsets 7, 20, 31, and 39; zero-based x/y are at 9/11;
direction is byte 33; new `u32le` appearance ID is at 41. Moves to `(2,1)`,
`(2,2)`, `(3,2)` with NORTH/EAST/WEST independently vary these fields. A
strict decoder validates all four reference replicas.

The 15-byte `0x006a` viewport delta begins `08 01 01`, contains a `u32le` tile
index at offset 3, and has eight zero bytes. Its value is conclusively the
zero-based linear turf index `x-1 + maxx*(y-1) + maxx*maxy*(z-1)`: observed
values 13 for `(2,2,2)` in 3x3x2, 8 for `(3,3,1)` in 3x3, 73 for `(4,4,2)`
in 7x7x2, and 24 for `(4,4,1)`. The 26-byte initialization subtype begins
`09 01 03` and carries the same `u32le` index at offset 14.

View changes independently prove words 6 and 7 of `0x003e` are viewport width
and height: radius 2 gives 5x5, radius 3 gives 7x7, and `"5x3"` gives 5x3.
A typed accessor exposes these dimensions while retaining the other ten words.

Across 1x1, 2x1, 1x2, 3x3, and 7x7 worlds, `0x003e` words 0/1 are exactly
`world.maxx/maxy`. Words 2/3 and 4/5 are derived spans, tracked independently
per axis: after client setup they are respectively `view_size + 12` and
`view_size + 4`. Thus rectangular 5x3 produces outer `[17,15]` and padded
`[9,7]`. Before setup the offsets are +10 and +2 instead. Words 8--11 are
horizontal-leading, vertical-leading, horizontal-trailing, and
vertical-trailing overscan cells. The pinned receiver at `0x100485a0` stores
the first pair together at `0x1040d018` and the second at `0x1040d01c`.
Downstream code computes each padded axis as
`view_size + leading + trailing` at `0x1004c054`, computes the view center as
`view_size / 2 + leading` at `0x1004c1b8`, and compensates unequal sides per
axis at `0x1002ac33`. The captures happen to be symmetric: all four are 1
before setup and 2 afterward. Changing `client.eye` and perspective does not
by itself emit `0x003e`. `ViewLayout` exposes the axis-paired overscan fields
and round-trips the complete body.

`ViewLayoutPhase` classifies the two captured uniform-overscan states as
before-client-setup (`1`) or ready (`2`). Layout validation checks the
statically proven `padded_span = view_size + leading + trailing` relation on
each axis and the capture-backed eight-cell outer/padded difference.
`ViewAxisLayout`, returned by `horizontal()` and `vertical()`, makes the axis
ordering explicit and exposes the receiver's padded-coordinate center
calculation (`view_size / 2 + leading`) and the checked outer/padded difference.
`VisibilityState::layout()` retains the complete validated layout rather than
normalizing asymmetric overscan. Static downstream use proves the padded-span
and center roles; the outer span is only known to reserve eight additional
cells in every retained target layout, so no more specific rendering name is
assigned.
Consecutive layouts now produce a `ViewLayoutDelta` that separately reports
world-dimension, core-view-size, and derived-span/overscan changes. This keeps
the observed `view` transition distinct from camera target state: isolated eye
and perspective changes still have no `0x003e` field. Identical retransmissions
do not advance the layout revision. A dimension-changing layout is rejected
transactionally if it would make the currently installed `0x006a` linear turf
index invalid.
`VisibilityState` combines a validated layout with the two proven `0x006a`
linear-turf-index forms, bounds indices by the supplied z-level count, and
derives one-based `(x,y,z)` coordinates. Cache and stat-panel `0x006a` forms do
not mutate this visibility position. Eye and perspective remain deliberately
absent from this state: their isolated changes did not emit `0x003e`, so the
retained traffic cannot identify a field for either property.

The pinned receiver dispatch distinguishes four captured selectors on this
shared outer packet: `04` is the exact eight-byte all-resources-cached
acknowledgement, `08 01 01` is the 15-byte visibility delta, `09 01 03` is the
26-byte initial visibility index, and `0f 01` begins the bounded stat-panel
envelope. Known prefixes are strict: malformed lengths or trailers do not fall
through as unknown packets. Other selectors remain lossless. Visibility state
records cache confirmation, stat-update count, and the last unknown selector
in addition to applying the two bounded linear turf-index transitions.

The API now exposes those transitions as `VisibilityIndexUpdate` with an
`Initial` or `Delta` phase and retains the exact three-byte control profiles
`09 01 03` and `08 01 01`. `VisibilityState` records which phase most recently
installed its bounded index, transactionally. The profile bytes remain named
as profiles rather than camera flags: isolated `client.eye` and perspective
changes provide no data-flow or packet differential assigning either property
to these words. Selector `06 01` likewise remains the documented unresolved
stat panel-list/selection refresh rather than being mislabeled as visibility.

## Required differential matrix

Offline/headless captures should vary one property per fixture: dimensions
1x1, 2x1, 1x2, 2x2, and two z-levels; turf and area boundaries; mob start
coordinates; icon and icon_state; direction, layer, plane, offsets, color,
alpha, invisibility, opacity, overlays, and underlays. Movement, appearance
mutation, creation, and deletion must then be compared with initialization to
identify incremental packet types.
