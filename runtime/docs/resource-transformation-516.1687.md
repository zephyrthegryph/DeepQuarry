# Resource transformation and cache semantics (BYOND 516.1687)

This note records the compiler-resource container, the byte-exact binary
transformation established by retained source/served pairs, and the remaining
cache-state boundaries. The analysis itself is reproducible offline.

## Bundle representation

The compiler file is a concatenated RAD record stream:
`payload-length:u32le | valid:u8 | payload`. A valid (`1`) RSC payload is
`type:u8 | unique-id:u32le | archive-time:u32le | original-time:u32le |
content-length:u32le | name:NUL | content`. A deleted/invalid (`0`) RAD slot
must be skipped by its outer length without interpreting its arbitrary payload.
The fixture timestamps confirm both time fields directly: for example
`resource_probe_v4.rsc` contains archive time `0x6a8f4b34`, equal to that
archive's filesystem mtime, and original time `0x6a8f4b30`, equal to
`probe-resource-v4.txt`'s mtime.

An offline inventory of all 27 entries in the 22 retained compiler archives
also establishes that `unique-id` is stable for identical bytes independent
of archive, archive timestamp, and name. The same 182-byte DMI occurs under
both `probe-icon.dmi` and `probe-icon2.dmi` in eleven entries and always has id
`0x1aa01630`; the same DMF occurs in three archives and always has id
`0x56ca6b5d`. This supports a content-derived identity, but CRC32, Adler-32,
MD5/SHA prefixes, FNV-1a, DJB2, Jenkins one-at-a-time, and Murmur3 do not match
the retained ids. The algorithm therefore remains unnamed rather than being
mistaken for any tested checksum.

DreamDaemon preserves the compiler entry framing, name, content length, outer
kind, and two opaque words. For binary resources it changes three values:

| resource | compiler type/id | bundle type/id | content |
| --- | --- | --- | --- |
| PNG | `06 / 3f607aa3` | `86 / 3f3e4605` | changed |
| DMI | `03 / 40550932` | `83 / 51e1f294` | changed |

Bit 7 means DreamDaemon-transformed and the low seven bits preserve the
compiler type. Fresh, retained full transfers for both the PNG and DMI made the
remaining algorithm reproducible. DreamDaemon applies a stateful XOR transform
to the resource content. Its initial state is the compiler resource id. For
each byte it XORs the low state byte with the input, then advances the state
from the transformed byte using wrapping 32-bit arithmetic:

```text
x = (transformed_byte + state) * 0x1001 + 0x7ed55d16
x = (x ^ (x >> 19)) ^ 0xc761c23c
y = (x << 5) + x + 0x165667b1
x = (y - 0x2c5d9b94) ^ (y << 9)
y = x * 9 - 0x028fb93b
state = (y ^ (y >> 16)) ^ 0xb55a4f09
```

The transformed resource id is the same four-byte transform over the
little-endian compiler id, with fixed initial state `0x45dd0ba6`. This derives
`3f607aa3 -> 3f3e4605` and `40550932 -> 51e1f294` exactly.

`Byond516ResourceTransform` implements streaming encoding and decoding;
`byond_516_transformed_resource_id`, `byond_516_transform_resource`, and
`byond_516_untransform_resource` provide complete-buffer helpers. Tests compare
all 658,295 PNG bytes and all 595,345 DMI bytes byte-for-byte against the fresh
DreamDaemon bundles, in addition to proving chunk-boundary independence and
round-trip recovery.

`rustydream-resources` provides strict, lossless `decode_rsc`/`encode_rsc`
support, including deleted RAD slots, and `compare_rsc_transform` for producing
field-level transformation evidence.

## Cache hit and miss

The server advertises zero or more packed `id:u32le | type:u8` records in
`0x000e`. In otherwise equivalent sessions:

- a complete cache hit adds server `0x006a` payload
  `04 00 00 00 00 00 00 00` before `0x00cd`;
- a miss omits that payload, and the client later selects a registered resource
  with `0x003c(index:u32le)` before requesting it with `0x009f`.

Consequently this `0x006a` form is named `CacheHitAcknowledgement`; it is not a
generic viewport-ready signal and must never be emitted merely because world
initialization has finished. The retained captures establish only the
all-advertised-resources-hit form. They do not show a per-entry hit bitmap,
partial-hit acknowledgement, invalidation, range resume, cancellation, or
resource-error packet.

Offline disassembly of the pinned client's `0x000e` handler confirms this is
not merely a capture gap for cache deletion. It loops over the payload as fixed
`u32 resource_id | u8 property` records until exhaustion, looks each resource
up, and computes cache-negotiation state. There is no record opcode or
variable-length deletion/invalidation branch. The adjacent `0x00fe` handler
similarly parses repeated resource/name registrations. Accordingly the typed
library has no cache-mutation enum and does not reinterpret reserved request
fields as cancel, resume, or error operations.

`ResourceCacheOutcome` encodes this asymmetry directly: `CacheMiss` emits no
acknowledgement, while `AllAdvertisedResourcesCached` emits the exact eight-byte
payload. The research server explicitly selects `CacheMiss` and therefore
cannot accidentally send the hit-only packet while still expecting the client
to register and request a resource.

`ResourceCacheOutcome::from_counts` makes partial-hit policy explicit without
inventing a bitmap: only a non-empty set where every advertised entry is
cached selects `AllAdvertisedResourcesCached`. Zero hits, some hits, and an
empty advertisement all select the no-acknowledgement `CacheMiss` path, while
an impossible cached count greater than the advertised count is rejected.

The resource selected by `0x003c` is authoritative. The id in the following
`0x009f` request did not select the second resource in controlled trials;
changing the registration index did. Implementations should bind a request to
the latest validated registration index and use its transfer id only for
subsequent content-part requests.

## Interrupted transfers

Retained controlled trials requested the same resource again before consuming
its prior transfer. DreamDaemon returned byte-identical metadata with the same
transfer id and began again at metadata part 0. Requests after consuming the
final part behaved the same way. Neither response carries the prior byte count,
next-part index, or another resume cursor. Static request dispatch likewise
contains no distinct cancel, range, resume, or transfer-error selector.

`ResourceTransferTracker` therefore models interruption as local state, not a
wire packet. `interrupt()` prevents late content from mutating the abandoned
transfer. Recovery requires fresh metadata through `restart_from_metadata`;
the metadata must preserve transfer id, part count, and declared encoded
length, and a successful restart discards prior progress and expects part 1.
A different transfer requires a new tracker. Failed restart attempts are
transactional and leave the tracker interrupted. This is intentionally a
full restart policy rather than speculative byte-range resume support.

The production server mirrors these constraints with one `ResourceServeState`
per connection. The latest validated `0x003c` registration is authoritative;
a request cannot borrow the advertised or transfer id from another
registration. Requesting the selected resource's advertised id emits fresh
metadata and replaces any partial transfer. Once metadata has been emitted,
the transfer id is accepted only for the exact next content part. Duplicate,
skipped, stale, and content-before-metadata requests are rejected without
advancing state. Selecting another registration abandons the old transfer, so
multiple resources proceed as independent sequential transfers rather than a
shared transfer-id namespace.

An explicit transport-interruption differential confirms the restart rule
across connections. A synthetic client requested metadata and content part 1
of a three-part resource, then closed TCP without requesting part 2 or sending
a cancel. A fresh synthetic connection to the same hidden DreamDaemon received
byte-identical metadata with the same instance-scoped transfer id
`0xf49ad3d8`, then successfully requested parts 1 and 2. DreamDaemon therefore
cleans up per-client progress on disconnect while preserving the resource's
instance transfer identity. It does not resume at part 2, and no cancel/range
packet is required. Exact metadata, outer headers, lengths, and content hashes
are retained in `headless-resource-interruption-516.1687/evidence.json`;
executable content bytes are omitted.
