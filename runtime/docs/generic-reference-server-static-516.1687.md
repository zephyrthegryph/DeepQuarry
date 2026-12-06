# Generic tag-3 server lookup static boundary (516.1687)

Artifact: `byondcore.dll` version `5.0.516.1687`, image base `0x10000000`,
SHA-256 `4FF6F320D0C63F006F9330CF2A8DDF855EE46C2D5952AAE2A0E38E2DA9AE1AA4`.
This pass used disassembly only; no BYOND process, GUI, registry, credential, or
network access occurred.

The stock packed-key projection is VA `0x10064a50`. Exhaustive direct-call
search over `.text` finds exactly:

- `0x100419af`, the prompt-value send path;
- `0x1004bb4d`, the shared generic-value serializer.

Reproduction:

```text
llvm-objdump -d byondcore.dll | find direct calls to 0x10064a50
```

No DreamDaemon generic-value receiver calls this helper. It is a producer-only
projection, so its branch topology cannot identify the server lookup table.

The exported client helper `DungClient::ValueToCid` is VA `0x1008a360` and
delegates to `0x10036cf0`. That callee switches on input values 1 through 4 and
performs client map-icon/Cid lookups, including generation checks against a
`u16` at object offset `0x2e`. `DungClient::CidToRef` at `0x10087b90` delegates
to `0x10028b80`, which has a broader client-side type switch. These routines
are useful confirmation that Cids are connection/client objects, but neither is
a DreamDaemon tag-3 consumer. Assigning their case numbers to DM mob/obj/turf/
area would therefore be an unsupported direction-crossing inference.

The complete `ValueToCid` switch does establish four client-local namespaces:

| selector | lookup | generation rule | returned CID namespace |
| --- | --- | --- | --- |
| 1 | none | none | `0x0f` |
| 2 | none | none | `0x0c` |
| 3 | table at `0x1041c374`, bounded by `0x1041c3b8` | object `u16` at `+0x2e`; compare only when requested and stored values are both nonzero | `0x02` |
| 4 | table at `0x1041c370`, bounded by `0x1041c3b4` | same | `0x01` |

An out-of-range/null table entry or nonzero generation mismatch returns the
null CID. Successful table cases preserve the supplied CID index; the later
subtype-`0x11` producer projects its low 12 bits into tag 3. RustyDream models
the combined wire-visible projection as `ClientValueCidSource::resolve`; it
deliberately keeps the later DM object-class authorization separate.

The complete `CidToRef` presentation switch routes CID kinds `1`, `2`, and `6`
to internal reference formatters with formatter selectors `3`, `2`, and `4`;
kind `3` uses the coordinate/turf path; kinds `11`, `12`, and `20` format
integer, float, and escaped-string values; and kinds `14`, `16`, and `19` use
other client object/reference formatters. Every other kind falls back to the
pinned null reference. This conversion to a DM reference string still does not
make numeric CID kinds DM atom-class enums.

Global-reference inventory finds the table-A storage/size mutation cluster at
`0x1005c0c0..0x1005c180`, the table-B cluster at
`0x1005c389..0x1005c452`, and joint teardown/zeroing at
`0x10060c28..0x10060ca0`. Numerous map/render consumers read both tables. This
proves bounded arrays with explicit teardown, but does not close which packet
registration branch chooses a free slot or assigns the generation at `+0x2e`.
Accordingly the protocol crate implements lookup/projection and stale checking,
not a guessed stock allocator or free-list policy.

The packet edge is closed far enough to populate the wire-visible namespaces.
The `0x0008` receiver at `0x1004a5c0` passes its primary object word as the
table-B index and its optional context word as generation to wrappers
`0x100789c0`/`0x10078a20`; those wrappers reach `0x1005c380`. This is the same
pair represented by RustyDream lifecycle `slot:u32` and repeated
`reference:u16` fields. Removal wrappers `0x10078500` and `0x10064860` clear
that exact table-B slot. The `0x0009` handler at `0x1003f9a9` passes
`target_index, 0, appearance_id` to table-A helper `0x1005c090`; table-A removal
uses `0x100784c0`/`0x10064750`. Consequently `ConnectionProtocolState` mirrors
successful lifecycle commits into table B and successful appearance assignments
into table A. DM class assignment remains separate because neither path proves
mob/obj/turf/area classification.

`SessionAction::resolve_client_cid` completes the generic tag-3 path for verb,
prompt, and mouse-tail values. The separate fixed mouse header retains its
full `u32` index. Official receiver probes establish kind 1 against the
appearance-assignment/screen table, so `resolve_mouse_primary_target` resolves
that form without applying tag 3's low-12-bit projection. Matching numeric
kind 2 is not treated as generic tag-3 table B: raw and generation-packed live
lifecycle slot candidates were rejected by DreamDaemon. Mouse source/target
ordering is explicit, while other header-kind policies remain unclaimed.

The server consumer trace reaches an existing connection-owned lookup and then
performs declaration-context conversion. Its table registration, allocation,
free producers and numeric kind meanings are not closed by reachable symbols
or direct calls in this bounded pass. Null/stale behavior is established only
at the external boundary: unregistered candidates in the live receiver matrix
produce null or no accepted object. No stock allocator is implemented from
that negative result.

RustyDream consequently uses an explicit population contract:

1. The server component that advertises a client-visible object registers the
   actual packed key and its application-level DM class in
   `ClientReferenceRegistry`.
2. Verb/prompt `SessionAction` resolution supplies its declaration-derived
   class mask.
3. Removal from that client-visible table removes the registry key.
4. Lifecycle `u16` references never populate this table implicitly.

`CLIENT_REFERENCE_BRIDGE_EVIDENCE_516_1687` records the producer address, its
two direct callers, the absence of a server call edge, and the separate
lifecycle-link boundary.

## SS13 runtime completeness boundary

The shared five-tag grammar is losslessly decoded and retained for registered
verbs, prompt replies, and mouse actions. `SessionAction::generic_value`
provides every form to server policy. Tag-3 values additionally resolve through
the automatically mirrored live CID tables, while `resolve_reference` applies
an explicit caller-populated registry and declaration class mask to verb,
prompt, and mouse actions. Unknown scalar meanings remain available losslessly
instead of being rejected or guessed.

This closes the SS13 wire/runtime requirement. Recovering whether the stock
native choice widget stores a selected entry as text or a reference is useful
producer provenance, not a prerequisite for accepting either form. Likewise,
mapping client table A/B entries to DM `mob`/`obj`/`turf`/`area` is application
policy supplied by the world implementation, not missing wire semantics.
