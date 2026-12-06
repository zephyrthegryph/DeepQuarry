# BYOND 516.1687 `0x0007` world-update receiver

This note records an instruction-level audit of the official 516.1687
`byondcore.dll` receiver at VA `0x10048890`. It supersedes the earlier model
that treated retained 95- and 105-byte packets as monolithic relocation
records. No GUI process or input automation was used; the DLL came from the
official 516.1687 Windows archive and was inspected offline.

## Shared prefix

The first byte is a flag mask. Bits `0x02` and `0x04` each read a pair of
`u16le` values. On the pinned path, the common fixed prefix ends at offset 39.
Bit `0x20` then reads one byte; bit `0x40` decodes one recursive internal
IValue through `0x10046320`. The retained 105-byte `0x67` packet has the
client-state byte at 39 and a one-byte reserved/null IValue tag at 40, so its
counted tail begins at 41. The retained 95-byte `0x07` packet has neither
branch and its counted tail begins at 39.

Consequently, offsets previously described as replicated object coordinates
are fields in the global prefix or counted-section control data. In
particular, offset 39 of the 95-byte form is section-1's count. It changes from
zero to three in the retained viewport differential; it is not an X
coordinate replica.

## Counted sections

Each section starts with a `u8` count. Retained references use the extended
four-byte form. Sections 1 through 8 add a `u16` context/generation word on
the pinned revision. The receiver loops and exact record widths are:

| Section | Receiver count | Record body after `ref:u32, context:u16` | Width |
| --- | --- | --- | --- |
| 1 | `0x1004928f` | none | 6 |
| 2 | `0x1004943a` | `u16, u16, u16` | 12 |
| 3 | `0x100496ab` | second extended reference | 10 |
| 4 | `0x1004977b` | `u8` | 7 |
| 5 | `0x1004983c` | second extended reference | 10 |
| 6 | `0x10049910` | four `u16` | 14 |
| 7 | `0x10049a27` | four `u16` | 14 |
| 8 | `0x10049b45` | two `u16`, then `u32` at revision `>=0x01ff` | 14 |
| 9 | `0x10049c69` | unconditional record `context:u16le`, then `count:u16be` and `count × (tag:u8, value:u32le)` through helper `0x1004b890` | `8 + 5×count` |
| 10 | `0x10049d45` | unconditional `u16`, `u32`, then visual helper `0x1004f550` | variable |

Section 9 is gated at revision `0x0200`; section 10 at `0x0202`. After all
sections, the receiver reads at most one trailing refresh/state byte if input
remains (`0x1004a0f7`–`0x1004a11e`). A section-10 visual record can itself
consume the remainder, so the trailing byte is not unconditionally present.
Any bytes after that single state byte are not read by this receiver path and
are retained as ignored padding. The encoder therefore permits padding only
when a trailing state byte is present; otherwise its first byte would
necessarily be interpreted as state on replay.

The section-9 helper first reads its entry count in big-endian order, then
consumes exactly five bytes per entry. `MapSection9Value5161687` keeps the
outer `id` separate from this bounded list; standalone decode/encode helpers
reject count overflow, truncation, and trailing bytes. `MapSection9State5161687`
and `MapPostSectionsState5161687` provide delayed commit APIs for callers that
have validated the complete world-update packet.

For the retained 105-byte packet, the first-six counts and boundaries are
`[0,1,1,1,1,1]`: section 2 is bytes 43–54, section 3 56–65, section 4
67–73, section 5 75–84, and section 6 86–99. Counts for sections 7–10 are the
zero bytes at 100–103 and byte 104 is the optional trailing state byte.

For the retained nonzero 95-byte packet, section 1's count is three and its
records occupy 40–57; sections 2–4 are empty, section 5 has one record at
62–71, and the cursor reaches section 7 at 73. Sections 7 and 8 are empty;
section 9 has one record at 76–83 (including its empty typed-value helper),
section 10 is empty, byte 85 is the trailing state byte, and bytes 86–94 are
ignored padding. The origin 95-byte profile instead has section counts
`[0,0,0,0,0,0,1,0,1,1]`: section 7 occupies 46–59, section 9 occupies
62–74, and section 10 owns bytes 76–94 through its terminal visual helper, so
no separate trailing state byte is present. The bytes formerly labeled
direct direction and appearance fields overlap these reference records. Any
DM-facing interpretation must therefore come from the reference/CID
projection, not from independent scalar fields.

## Compatibility consequence

These packets are viewport/map-world deltas containing compositions of
reference mutations. They are not single operations on a connection-implicit
mob. State application must process section records transactionally and must
not mutate an inferred implicit position, direction, or appearance from the
old overlapping offsets. The 47/53/57 container-correlated forms share the
same outer grammar and require the same structural treatment.

The protocol API therefore represents retained 95/105-byte forms as one
`MapUpdatePayload::WorldUpdate` containing the decoded prefix and ten section
vectors. `WorldStreamState` reports a state-neutral `WorldUpdated` delta with
the ten validated counts; it does not infer an implicit turf, direction, or
appearance until individual record destinations have DM-level evidence.
