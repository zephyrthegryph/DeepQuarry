# Stateful world-stream decoding (516.1687)

Some server packet bodies cannot be decoded correctly from their outer packet
type alone. `0x0020` terminates its run stream only after the negotiated number
of world cells has been produced. `0x0008` reuses several record grammars and
references appearances and atoms introduced by earlier packets.

`WorldStreamState` is the canonical ordered decoder for these families. It:

- bounds `maxx * maxy * maxz` before accepting world dimensions;
- uses that exact cell count to strictly decode area composition;
- registers `0x0026` appearance identifiers before atom use;
- classifies the six capture-backed `0x0008` creation, removal, appearance,
  movement, direction, and combined movement/direction forms;
- rejects unknown or concurrently reused atom references, duplicate removals,
  removal slot/reference mismatches, and unknown appearance identifiers;
- validates every typed atom creation/movement coordinate against negotiated
  `maxx`/`maxy` before mutation, matching the existing map/viewport bounds;
- applies updates transactionally, so malformed or out-of-order traffic does
  not partially mutate connection state;
- converts proven zero-based viewport indices to one-based `(x, y, z)` using
  `x-1 + maxx*(y-1) + maxx*maxy*(z-1)`.

The first creation word and the removal word are the same zero-based lifecycle
slot: controlled creation/removal pairs establish `slot:u32le, reference:u16le`
as the removal key. Both components are now checked before mutation. A removed
pair leaves the live set and its reference may subsequently be introduced
again; duplicate live references and duplicate records inside one removal
batch remain errors. The ten-byte removal trailer, nine-byte creation trailer,
and unresolved view control words remain lossless and unnamed. The stateful API
deliberately does not accept unseen lifecycle lengths as a known form.

For `0x0007` containment traffic, `WorldStreamState` tracks the connection-
implicit target's location class transactionally. Capture-proven source
grammars (detached/turf/container) are checked against established state, and
the destination container slot must already exist in the lifecycle table. The
first update may begin from `Unknown`; later mismatched source classes are
rejected without mutation. The 47-byte nested form additionally identifies its
source container lifecycle slot at offset 17; once containment is established,
that slot must match the current container before a move to another container.
Container coordinates describe the container's
effective map position, while the wire exposes no independent child coordinate
or stable child reference for these forms.

`MAP_RELOCATION_GRAMMAR_BOUNDARY_516_1687` records the corresponding negative
boundary: the five known fixed lengths each carry one implicit-target
outer operation. Its legacy `has_record_count = false` means there is no outer
relocation-batch count; it does not mean the shared payload body is uncounted.
The 95/105-byte forms contain one-byte-counted reference sections after their
common prefix. Multiple implicit targets still arrive as separately ordered
outer state transitions; concatenated relocation payloads are not accepted as
a typed batch. The reference records' DM-level child/source roles remain
unproven.

The `01 00 count` creation discriminator is shared by ordinary object batches
and initial bootstrap records. Ordinary records are identified by five equal
reference replicas and expose slot, x/y, direction, and appearance. Bootstrap
records instead prove only their sequential slot and reference; their remaining
bytes and any deeper atom-class identity stay opaque. Mixed ordinary object
types use the same 53-byte record grammar, so no speculative mob/obj/turf class
tag is exposed.

A receiver-switch audit did not establish another operation discriminator or
record size beyond these six families. `01 00` is not a globally unique
creation prefix: captured fixed-size appearance/spatial/direction updates can
begin with the same bytes, so creation additionally requires its count-derived
12-or-65-plus-byte shape. `01 01` is authoritative for removal. Canonical
unknown encoding refuses bytes that fully classify as any known lifecycle
grammar, preventing callers from relabeling a valid known packet opaque while
preserving genuinely unresolved prefix collisions and lengths losslessly.
`AtomLifecyclePayload::form()` exposes this exhaustive six-family
classification without discarding the bounded raw records. The checked
official corpus contains only empty/bootstrap creation batches; retained
differential fixtures cover the ordinary and incremental families. No seventh
grammar is promoted from an arbitrary unknown length.

A deeper instruction-level audit of pinned `byondcore.dll` maps the receiver
topology without claiming fixed widths for unseen records. At `0x1004a5c0` it
reads one header byte: bit `0x01` resets receiver lifecycle state, while bits
`0x02` and `0x04` each add one `u16` header field. The body then contains ten
counted sections; the final two are version-gated (`>=0x0200` and `>=0x0202`).
Each count is one byte. Records are not generally fixed-width: every loop first
calls the context-dependent object/reference reader at `0x102b7e10`, may read
an additional context word, and then consumes section-specific fields. The
first five section counts are part of the common path; later sections are read
only while bytes remain, in addition to their version gates.

This control flow explains why a universal `count * fixed_size` parser would
be unsound even though the captured creation and removal sections have stable
sizes. `ATOM_LIFECYCLE_RECEIVER_TOPOLOGY_516_1687` exposes the proven masks and
section counts. The canonical decoder continues to type complete captured
layouts and preserves an unrecognized header losslessly and state-neutrally;
known-family prefixes with truncated or contradictory counts remain errors.
An exhaustive 0..255 one-byte header test protects that forward-compatible
boundary.

The shared reference reader at `0x102b7e10` takes a mode byte. Mode zero reads
one little-endian `u16`; nonzero mode reads one little-endian `u32`. Both paths
normalize into a `u32` and advance the common cursor by exactly 2 or 4 bytes.
`LifecycleReferenceWidth` exposes this boundary without assuming which mode a
future negotiated session selects. Retained 516.1687 lifecycle records use an
extended four-byte primary slot followed, where enabled, by a compact two-byte
reference/context word.

The completion audit pins the remaining global branches. Header bits `0x02`
and `0x04` each skip one opaque `u16`; higher header bits are ignored by the
pinned receiver and remain preserved as unknown. Per-record context words
begin at revision `0x01c0`. Section 2 switches from signed byte deltas to
absolute `u16` coordinates at `0x01d0`, and gains its explicit third `u16` at
`0x0200`. `LifecycleHeader5161687` and the topology gates expose these facts,
with an exhaustive 256-header cursor test.

Every section body has a bounded component decoder, canonical encoder, and
state projection for the pinned target. `LifecycleMixedPacket` now composes
all ten sections in receiver order through an explicit
`LifecycleMixedCodecContext`; it is integrated with `ServerPacket` and the
context-aware `OutboundServerBuilder::encode_lifecycle_mixed`. The owned state
projection commits transactionally. The older borrowed six-form classifier is
retained for capture-oriented callers that do not have negotiated context.

Sections 1–8 carry their record context word from revision `0x01c0`. Sections
9 and 10 carry it unconditionally. Before `0x01d0`, section 2 carries signed
byte deltas resolved against the connection's explicit receiver origin; later
revisions carry absolute coordinates, with the third scalar appearing at
`0x0200`. Section 10 is restricted to zero or one record and is terminal: its
length-delimited visual block is followed by the property stream consuming the
packet remainder. The canonical walker rejects unknown header flags,
contradictory revision representations, overlarge counts, malformed property
tails, and trailing bytes.

The ten loop bodies have the following statically proven shapes after their
leading reference (an optional context `u16` precedes these fields in sections
1–8): section 1 has no fixed scalar; section 2 has three `u16`; sections 3 and
5 read a second reference; section 4 has one `u16`; sections 6 and 7 have four
`u16`; section 8 has two `u16` plus a version-dependent scalar tail; section 9
has one `u16`; section 10 has one `u16` followed by a variable nested payload.
Sections 9 and 10 are gated at `0x0200` and `0x0202`. These facts are exported
as `LIFECYCLE_SECTION_DESCRIPTORS_516_1687`.

The receiver callees prove mutation families, but not stable DM-facing names
for every section. Accordingly the public descriptors use ordinal sections and
field shapes instead of labeling an unseen loop “movement” or “appearance”
from analogy. Section 8 is now bounded by its receiver-version branch, and
section 10 is no longer a record-boundary barrier: its nested receiver starts
with a little-endian `u16` body length.

This state is per client connection: atom visibility and reference lifetime
are properties of that client's ordered stream, not global world state.
Correlating count positions rather than callee names maps the captured
operations safely: section 1 is removal; section 2 carries both creation and
spatial records; section 4 is direction; section 5 is appearance. A combined
movement/direction packet has one record in sections 2 and 4, proving that a
packet is a composition of sections rather than a single operation opcode.
Sections 3 and 6–10 remain unnamed. `LIFECYCLE_SECTION_SEMANTICS_516_1687` and
`AtomLifecyclePayload::section_counts()` expose this mapping, including batched
multi-record creation/removal forms.

The section-10 callee at `0x1004f550` constructs the client's particle state. It consumes the
declared body, stores three `u16` scalars, a version-dependent scalar (legacy
`u16`, pinned-path `f32`/raw 32-bit word), nine 32-bit words, a `u8`-counted
matrix vector, and a `u16`-counted gradient vector whose non-empty form has two
flag bytes. The declared length ends there; particle property records follow
outside that block. Their value reader at `0x1004efa0` is recursively
self-delimiting (`tag:u8, length:u16, metadata:u8, body`), with null, scalar,
3-vector, 20-float color-matrix, binary-composition, float-pair-list, and
transform-pair-list branches. `LifecycleParticleValue` bounds recursion and
list counts, while unknown tags preserve their declared body losslessly. The
sixteen receiver-recognized property codes are exposed without guessing DM
names; unknown property codes use the receiver's marker plus optional
length-delimited skip body.

This removes sections 8 and 10 from the framing blockers, but not from the semantic
compatibility gaps: complex property effects cannot yet be constructed from
typed DM values. The unresolved DM-facing names of sections 3, 6, and 7 remain
material lifecycle risks for a general SS13 workload.
A further callee trace narrows the unresolved sections without over-naming
them. Section 3 resolves a primary map icon, stores the connection generation
at object offset `0x60`, and stores the secondary wire reference directly at
offset `0x64`; this is a reference-link mutation, but static flow alone does
not distinguish loc/visibility/eye ownership. Sections 6 and 7 store four
`u16` values as packed pairs at map-icon offsets `0x10`/`0x14` and
`0x18`/`0x1c`; section 7 also derives an icon-cell-alignment flag using the
negotiated icon dimensions. The four values are therefore exposed as a signed
X/Y and unsigned width/height rectangle. Section 8 is an interpolated-position mutation: it
stores X/Y at `0x20`/`0x22`, a float scalar at `0x24`, preserves the old packed
position at `0x44`, and adjusts render offsets `0x38`/`0x3c` by the delta.
The exact wire branch is four bytes (`x:u16,y:u16`) before receiver revision
`0x0200`, with the interpolation scalar taken from receiver-local state; at
`0x0200` and later an explicit four-byte float follows. Consequently section
8 has no arbitrary variable tail. `LifecycleInterpolatedPosition` and its
state projection cover both branches and preserve the float bits exactly.
Section 9 replaces a typed-value list through `0x1004b890`: a `u16` count and
exactly `count` records of `tag:u8, value:u32le`, with reference-count changes
for tag 1. A strict standalone list codec rejects truncation and trailing
bytes. Section 10 enters a nested variable visual/state parser. These are
exported as
`LIFECYCLE_RECEIVER_EFFECTS_516_1687` so future captures can attach DM names
without changing the proven cursor model.

Further consumers narrow section 3 without proving a DM property name. Offset
`0x64` participates in render dependency/invalidation walks and links entries
between client-local render tables. This proves an owned reference link, but
does not distinguish `vis_contents`, plane grouping, or another internal
render relation. `LifecycleReferenceLinkState` therefore validates both ends
against the connection's live reference set without assigning one of those DM
names. Sections 6 and 7 likewise remain ordinal rectangles: only section 7 is
proven to control the icon-cell-alignment optimization bit. Naming either as a
specific DM bound would still exceed the static evidence.

Overlay and underlay changes in retained fixtures allocate a new `0x0026`
appearance and use section 5's ordinary appearance reassignment; they are not
evidence that one of sections 6–10 is a separate overlay opcode. Likewise,
screen images use selectors `0x0033`/`0x0034`, not an inferred lifecycle
section. No client-eye or visibility label is assigned to section 3 until a
controlled packet identifies which reference relationship its `0x64` field
represents.
