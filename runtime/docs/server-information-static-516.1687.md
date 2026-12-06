# Server-information identity static analysis (516.1687)

This note records the offline analysis of packet `0x0072` identity fields. No
generator is implemented because the generation inputs are not yet proven.
The server must configure an instance word and, for the built-in interface,
use the capture-pinned token exposed by the protocol crate.

The API calls the interface/token distinction an interface *profile*. The
caller-supplied `world.hub` is encoded separately. This classification is not
a hash algorithm and does not justify deriving a custom token from hub or DMF
bytes.

The protocol API now also exposes
`decode_server_information_516_1687`, which composes the outer world-name,
`SR`/status/instance tail, and exact variable-length remainder validators. This avoids
the former failure mode where dispatch accepted a valid leading world name but
callers forgot to validate one of the nested target boundaries. Its
`instance_word_is_generator_shaped` accessor checks the statically proven
non-negative 31-bit generator range without rejecting forward-compatible raw
packets in the ordinary decoder.

## Pinned binaries

- `dreamdaemon.exe`: 268,800 bytes, SHA-256
  `d410d44cade616cb5ef57a440a4c531eb5f6589eeb56211682d1ca6a10ff8999`.
- `byondcore.dll`: SHA-256
  `4ff6f320d0c63f006f9330cf2a8ddf855ee46c2d5952aae2a0e38e2da9ae1aa4`.

DreamDaemon imports its server implementation from `byondcore.dll`; the
relevant implementation is therefore not in DreamDaemon's small executable.
The analysis below uses image base `0x10000000` for the 32-bit core DLL.

## Corpus constraints

All 16 retained official captures use lowercase token
`c2d87b11ceb54461753f8434311d9a80`. They span independent daemon launches,
world names, DMBs, resource sets, cache outcomes, and session handshakes. Three
connections to one continuously running instance retain instance word
`0x5f1e78cf` while all per-connection handshake values change. Independent
daemon launches change the instance word.

Consequently:

- the instance word is instance-scoped, not session-scoped;
- the token is not derived from the handshake, DMB, RSC, world name, or
  instance word;
- the token is safe to pin only for the observed built-in `default` interface;
- a custom-interface token cannot yet be generated safely.

The token is absent as a literal from both pinned binaries. It is also not the
MD5 of either binary or the installed `cfg/byond.dmf` (whose MD5 is
`0f03da616b490487d61d00fc71ba6639`).

## Static call paths established

The core DLL exports three MD5 entry points:

- `md5` at RVA `0x25c590`;
- `md5file` at RVA `0x25cfd0`;
- `md5sum` at RVA `0x25d110`.

`md5file` and `md5sum` call the MD5 core at RVA `0x25c6a0`, then format each of
the 16 digest bytes through the `%02x` literal at VA `0x103bd898`. This proves
where lowercase 32-hex MD5 strings are produced, but not that the `0x0072`
token uses either entry point.

The only direct static call to `md5file` found in executable code is:

```text
anonymous helper 0x10182120
  -> file-opening helper 0x1016aa80
  -> md5file 0x1025cfd0
  -> MD5 core 0x1025c6a0
  -> hexadecimal formatter using 0x103bd898 ("%02x")
```

That helper switches on resource-type-like values `0x06`, `0x0c`, and `0x27`
and has separate in-memory hashing behavior, so current evidence associates it
with resource handling, not packet `0x0072`. Treating it as the token generator
would be an unsupported jump.

The `"SR"` literal is at VA `0x103ba924` and has references from multiple
unexported routines, including `0x101ced76`, `0x101de589`, and `0x101e03e1`.
Those routines build data through shared string/buffer helpers, but symbol-free
static disassembly does not establish which one constructs `0x0072` or where
its instance word originates. No proven data-flow edge from these references
to the MD5 routines exists.

## Instance-word generator trace

The `0x0072` send paths at VAs `0x101ced18` and `0x101de584` write global
`0x10431f54` in the exact position of `instance_word`. The sole initialization
store is at `0x10227dd6`, immediately after a call to `0x1029fb00`.

That function imports `_time64`, `srand`, `rand`, and `clock` from the Windows
UCRT and has a one-time seeding branch. On its first process call it performs:

1. `srand((u32)_time64(NULL))`;
2. one discarded `rand()`;
3. combine three `rand()` results as
   `((a << 12 | b) << 12 | c) & 0x7fffffff`;
4. `srand(clock() + combined)` using wrapping 32-bit addition;
5. one discarded `rand()`;
6. combine the next three `rand()` results by the same formula and return it.

Later calls skip the reseed branch and only perform step 6. The protocol crate
now exposes the exact bounded combiner and reseed arithmetic for offline
analysis. It does not claim a capture-reproducing generator: the actual UCRT
state depends on launch-second and process-clock inputs that were not retained,
and the RNG implementation is imported from the host runtime rather than
embedded in the pinned BYOND image. Production servers should therefore
generate one non-negative 31-bit value at world-instance startup and retain it
for every client, rather than regenerating it per connection.

## Token construction trace

The same send paths obtain the `world.hub` string through the server object's
field at offset `0x84`; they do not call `md5`, `md5file`, or `md5sum` while
assembling `0x0072`. The known MD5 resource helper at `0x10182120` still has no
data-flow edge to the interface token or either send site. Consequently an
exact token generator remains unproven and is not implemented.

The owning object chain and field representation are now statically bounded:

- global `0x1042d778` points at the outer server/world object;
- its `+0x0c` member is allocated as a `0x324`-byte inner object in the
  construction path at `0x1010f620` and initialized by `0x10246dd0`;
- the inner base constructor at `0x10248030` initializes `+0x84` to the
  invalid handle sentinel `0x0000ffff` (VA `0x1024813b`);
- `0x10226d20`, called by both packet emitters with the value of `+0x84`, is
  a bounded string-table lookup. It indexes the pointer table at
  `0x10430bf0` only when the handle is below the count at `0x10430bf4`, and
  otherwise returns its empty fallback string object;
- the deserializer beginning at `0x1024c370` writes `+0x84` from four bytes
  read little-endian from its input stream. In the current-format path the
  write is at `0x1024c77a`; the legacy/version-gated path reads the same field
  only for format versions at least `0x114` and writes it at `0x1024c897`.

This rules out an inline remainder object and a send-time digest. The
field is the serialized `world.hub` string-table reference. Controlled headless
differentials now prove that its runtime referent is emitted as its own
NUL-terminated field at the start of the `0x0072` remainder; it is not the
32-hex token nested later in that remainder. It also supplies two useful rejection
constraints for future tooling: `0xffff` means uninitialized/missing, and any
handle greater than or equal to the live string-table count cannot be the
token source. Neither constraint reveals how the referenced string-table
entry was originally constructed.

### DMB string-table loader boundary

The only call to the inner-object deserializer is at `0x1011850f`; its input
is the active DMB `FILE *`. String-table loading happens separately at
`0x1011a060`, called from the same sequential world loader at `0x10118d58`.
For the compatibility format used by the pinned DMBs it reads a `u16` entry
count into `0x10430bf4`, allocates the pointer table at `0x10430bf0`, and then
calls `0x1024c1e0` once per entry. The newer format widens the count to `u32`.

The entry codec is position-keyed but is not a cryptographic transform:

1. Read a little-endian `u16`, XOR it with `(ftell(file) - dmb_base) & 0xffff`
   where `ftell` was sampled immediately before the two encoded bytes.
2. A decoded `0xffff` denotes another 65,535-byte length chunk; accumulate
   chunks until a different value supplies the final length.
3. For byte index `i` of the string body, XOR the stored byte with
   `((body_file_offset - dmb_base) + 9*i) & 0xff`.
4. Append an in-memory NUL; the terminator is not read from the DMB.

`dmb_base` is captured at `0x10119334` as `ftell(file)-1` when the loader has
just recognized the leading `w` of the textual `world bin ...` header. Thus it
is zero for the retained standalone DMB files, while the subtraction also
supports an embedded world beginning at a nonzero file offset.

One nearby field must not be confused with the `0x0072` token. Immediately
after the configuration object is deserialized, `inner+0x20` is resolved and
validated as a 32-character hexadecimal string at `0x1011852e` through
`0x101185dc`; failure follows the `"Bad world!"` path. The packet emitter reads
the world name from `+0x24` and the interface token from `+0x84`, so this
validated `+0x20` value is a separate world-file integrity/identity field.

The entry codec alone is not sufficient for a safe standalone parser because
the string-table section offset is determined by all preceding
version-dependent world sections. The implementation therefore walks those
sections strictly instead of guessing offsets from accidentally plausible
decoded shapes.

The resources crate now contains a strict pinned-version parser which walks
the 516/514/468 header, grid, class and mob records to the string table, checks
the declared aggregate byte count and NQCRC footer, then walks the remaining
tables to the world record. It maps `inner+0x84` to the serialized `world.hub`
slot. Across the retained initialization-settings DMBs that slot is `0xffff`
and the captured default token does not occur anywhere in the authenticated
string table. These checked-in DMBs therefore cannot, without a later
mutation, produce the retained capture's `c2d87...` value.

### Post-load sentinel audit

The immediate post-deserialization call at `0x10118514` is **not** a default
token setter. `0x10225e20` feeds the four raw bytes at `inner+0x84`, then the
four bytes at `inner+0x20`, then an optional runtime string into `0x102455c0`.
The latter is the table-driven, big-endian CRC-32 update routine (table
`0x104322a0`, initialized with polynomial `0x04c11db7`). It returns the
updated CRC and never writes through the supplied byte pointer. The call
observes the sentinel; it does not replace it.

The only statically proven non-deserializer write path to this field is the
ordinary world-variable assignment case at `0x1017689c` through `0x101768e8`.
It compares the proposed string with the current referent, interns the new
string handle, stores it through `0x10221d60`, recomputes the CRC, and notifies
existing connections. This is explicit mutation semantics, not a built-in
default generator; no fixed string or digest producer feeds it.

Static analysis therefore does not support automatic replacement of
`0xffff`. The retained capture and checked-in DMB cannot be treated as a
proven artifact pair: either the captured world contained a different
serialized value or startup DM code assigned it before `0x0072`. Without that
exact artifact or assignment trace, the token provenance is underdetermined.
No generator is implemented.

### Controlled `world.hub` differential

Two otherwise-identical worlds assigned `world.hub` to `rustydream.alpha` and
`rustydream.beta`. Hidden, PID-tracked DreamDaemon 516.1687 instances were
queried by the synthetic initialized client. Their `0x0072` remainders begin
`01 | world.hub:NUL | 00 | "default":NUL`; the supplied hub strings changed
exactly with the DM assignment, while the later token stayed
`c2d87b11ceb54461753f8434311d9a80` in both captures. Sanitized frames and
fixture provenance are retained in
`captures/headless-world-hub-516.1687/differential.evidence.json.txt`.

This disproves the earlier whole-remainder-referent interpretation. The hub
referent, interface name, and interface token are three distinct wire fields.

## Remaining proof needed

1. Recover the producer or symbolic meaning of the independent 32-hex token.
   Two byte-distinct custom DMFs now prove it is unchanged by raw DMF text,
   compiled DMB/RSC identity, and custom-interface resource id. Together with
   the hub differential, every controlled target world uses the same pinned
   value, so compatibility no longer requires inventing a generator.

Until those exist, callers should use an explicit instance-scoped value and
the pinned default-interface profile validator rather than a guessed formula.

For a genuinely configured custom value,
`encode_configured_server_information_516_1687` accepts a validated remainder
whose `world_hub` field is explicit and independent from the interface/token
fields. It never guesses a token from the hub string.

The protocol crate now provides
`encode_pinned_default_server_information_516_1687` for that exact safe case.
It constructs the complete nested payload from a world name, status, and one
instance-scoped 31-bit word, while pinning the corpus-backed built-in-interface
remainder. It rejects embedded NULs and high-bit instance values. The API name
intentionally says `pinned_default`: it is not a token generator and must not
be used to claim compatibility with a custom DMF or an arbitrary serialized
`world.hub` value.

### Controlled custom-DMF differential

The retained `custom_dmf_alpha` and `custom_dmf_beta` fixtures hold world name,
DM code, and `world.hub` constant while changing window/control names,
dimensions, title, geometry, and control count. Their DMF, DMB, and RSC MD5s
are all different, and their compiler interface resource ids are respectively
`e222873b` and `9806333d`. Packet `0x00ef` changes to those exact ids and
packet `0x00af` carries the corresponding raw DMF text. In contrast, both
`0x0072` packets retain `interface_name="default"` and token
`c2d87b11ceb54461753f8434311d9a80`; only the process-scoped instance word
differs. Thus neither field identifies or hashes the custom DMF resource.
