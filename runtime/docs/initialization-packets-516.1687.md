# BYOND 516.1687 initialization packet differentials

These observations use the hidden stock DreamDaemon and the GUI-free synthetic
client. Each fixture changes one declared world property.

## Tick interval (`0x0037`)

The eight-byte payload is `milliseconds:u32le | milliseconds:u32le`. Three
controlled settings establish the unit and duplicate:

| DM setting | Payload |
| --- | --- |
| `fps = 10` | `64 00 00 00 64 00 00 00` (100 ms) |
| `fps = 20` | `32 00 00 00 32 00 00 00` (50 ms) |
| `tick_lag = 2` | `c8 00 00 00 c8 00 00 00` (200 ms) |

Changing `world.view` from 2 to 4 or map dimensions from 3×3 to 7×5 did not
change this packet. All retained server emissions duplicate the value.

Static receiver analysis shows that equality is an artifact of the retained
server emissions, not a client requirement. Selector `0x0037` dispatches to
`0x10040b1c`. The first word is stored at `0x1040d4b8`; if a second word is
present it is stored independently at `0x1040d4c0`, with zero falling back to
the first. The client computes the runtime/base ratio at `0x10040b78`, derives
separate rounded `100 / interval` values, and converts both intervals to
microseconds for scheduler bounds at `0x10040c49`. Thus the statically accepted
forms are four bytes (base only) and eight bytes (base plus runtime interval),
and divergent nonzero words have distinct behavior. `TickInterval` preserves
the absent, zero, equal, and divergent forms and exposes the effective fallback
semantics.

## Negative and unchanged evidence

Across the `fps`, `tick_lag`, `view`, and map-size differentials, `0x003b`,
`0x00ef`, `0x00c8`, `0x008d`, `0x0071`, and `0x00cd` remained byte-for-byte
stable. This rules those particular settings out for those packet fields but
does not assign their semantics. Map dimensions and view did change `0x003e`,
whose twelve-word layout is documented separately.

A no-map world (`maxx=maxy=maxz=0`) likewise left those packets unchanged and
set the first two `0x003e` words to zero. Changing `world.name` changes the
leading NUL-terminated string in `0x0072`, as expected from its existing typed
server-information prefix; the remaining initialization controls stayed
stable.

Setting `world.status = "controlled-status-marker"` inserts that value in the
`0x0072` tail. Its now-confirmed prefix is `"SR" | 00 | status:NUL | nine zero
bytes | instance_word:u32le`; the previously observed empty status made its
terminator look like a tenth reserved zero. The following remainder is
variable-length when `world.hub` is set: `01 | world.hub:NUL | 00 |
interface-name:NUL | ...`. Hidden alpha/beta differentials prove this field is
the exact caller-supplied hub and is independent of the later interface token.

## Interface and resource phase fields

Zero-, one-, and two-initialization-resource fixtures identify a count at
bytes 8..12 of the 41-byte `0x003b` body. The count was exactly 0, 1, and 2 and
matched both the subsequent five-byte `0x000e` entries and `0x00fe`
registrations. Custom-interface differentials initially appeared to affect byte
0, but isolated proc overrides found the actual cause: both the movement world
and a `client.Click()`-only world set byte 0 to one, while default-client and
`client.North()`-only worlds left it zero. It is therefore typed as
`custom_click_handler`. An included custom DMF emitted `0x00af` and selected its
resource in `0x00ef` without changing this field.

The `feature_flags` word was `0xa140` for the default client, `0xa340` with only
`client.North()` overridden, and `0xa344` with `client.Click()` overridden.
This correlates `0x0200` with these built-in client input-proc overrides and
`0x0004` specifically with `Click`; the decoder retains the complete word so
unknown combinations remain representable.

Icon-backed worlds set byte 3 to one, while text- and sound-resource worlds
left it zero; it is exposed as `icon_resource_present`. One and two atoms using
the same DMI both retained count one, corroborating that bytes 8..12 count
advertised initialization resource bundles rather than atoms or logical icon
uses. The icon samples also changed `feature_flags` from `0xa340` to `0xa300`,
but that individual bit remains correlation rather than an assigned meaning.

With `client.authenticate = 1`, the same headless guest bootstrap completed but
the feature word changed from `0xa140` to `0x2140`. This isolates bit `0x8000`
as authentication-policy-related, while avoiding a stronger name until other
authentication modes are sampled.

The three controlled flag differentials are now exposed independently by the
codec: `0x0200` for a built-in input-proc override, `0x0004` specifically for
`client.Click()`, and `0x8000` when authentication is disabled. The complete
word is still retained because the other bits have not been assigned. Bytes
23..32 are `Commands\0` in every archived 516.1687 phase-two body and are
exposed as a fixed-width, binary-safe command-category field. The bytes on
either side remain part of the lossless raw body rather than receiving
speculative names.

## Client phase one (`0x001a`)

Offline disassembly of the pinned Dream Seeker locates the phase-one builder at
`byondcore.dll` VA `0x1003c550`. It initializes outer selector `0x001a` and,
for client versions at least 421, parses a persistent 32-character hexadecimal
configuration value into sixteen binary bytes before appending it to the
packet. In every retained desktop capture those bytes occupy payload offsets
27..43. The typed codec now exposes this as `persistent_client_token`; this is
an encoding/lifetime name, not a claim that it is a ckey, password, or
authentication credential.

The exact owned layout is therefore
`common-prefix[23] | world-scoped-word:u32le | persistent-client-token[16] |
opaque-byte:u8 | identity-form:u8 | opaque-trailer[5]`. The remaining 29 opaque bytes still lack
safe semantic names.

A hidden headless single-byte matrix now partitions the ordinary common
prefix more tightly. Offset 0 is the leading empty-field terminator; changing
offset 1 or any byte at offsets 2..21 makes stock DreamDaemon return rejection
reason 6, while changing offset 22 is accepted. The API exposes this as
`proof_marker:u8 | proof[20] | trailing:u8` through
`common_identity_fields()`. “Proof” names only the demonstrated receiver
validation boundary—the account namespace and algorithm are still unknown.
The sanitized 29-case observation is retained under
`captures/phase-one-common-identity-matrix-516.1687`.

The offline producer/consumer trace does not expose a defensible hash or
signature recipe. The 20-byte width alone is insufficient to call the field a
SHA-1 digest, and the verified inputs cannot be separated from client-local
account/session state without reading credentials. The protocol therefore
provides `ClientPhaseOneIdentityVerifier5161687`: servers inject their own
identity policy after strict structural decoding. Its result is deliberately
limited to accept or the stock receiver's reason-6 rejection boundary; no
retained proof bytes or machine credentials are built into the library.
`ConnectionState::accept_packet_with_phase_one_verifier` applies that policy
transactionally before advancing to phase two.
The address-level reproduction steps and negative findings are recorded in
`phase-one-proof-static-516.1687.md`; the typed evidence constant is
`CLIENT_PHASE_ONE_PROOF_ALGORITHM_EVIDENCE_516_1687`.

Controlled overrides establish a consumer-side bound for the world-scoped
word: zero, the current server instance word, and archived-world values were
accepted by the unauthenticated target path without changing cache/resource
selection. `CLIENT_PHASE_ONE_WORLD_WORD_EVIDENCE_516_1687` records that it is
not an instance-word or resource-selector match; its positive purpose remains
unknown.

The prefix does have one proven structural boundary: the serializer treats its
first NUL as the end of a field, and the guest-only provider text is inserted
immediately after that delimiter. `prefix_field_boundary()` exposes the two
slices without naming either as an account, key, or credential. In every
retained desktop packet the first field is empty, the post-token byte is
`0x47`, and the five-byte trailer is zero; those invariant observations are not
enforced because neither the receiver data flow nor a differential identifies
their purpose or proves that alternatives are rejected.
`suffix_profile()` exposes the combined retained desktop pattern
`47 | 16 | 00 00 00 00 00` without assigning meanings to the post-token byte
or trailer. Other lossless values remain explicitly classified as such.

The branch selector itself is proven: the ordinary serializer writes `0x16`
and the Steam guest serializer writes `0x1a`. The strict form decoder and form
encoder now reject any other ordinary selector. The lower-level fixed-width
encoder remains the explicitly lossless building block for static experiments
with opaque fields.

The builder's `DungClient::IsGuest()` branch is fully bounded statically.
Immediately after the first NUL-terminated field it appends byte `ff`, then
the guest identity object's unsigned 64-bit value in canonical decimal ASCII
and `@steam\0`. Later, where the common branch writes selector `16`, it first
writes a CRC word and selects `1a`. The extension is therefore
`ff | decimal-u64 | "@steam" | 00`, 9 through
28 bytes inclusive, followed later by a four-byte little-endian CRC before the
selector. The complete guest payload is 63 through 82 bytes.

The CRC routine at pinned VA `0x102455c0` is the MSB-first CRC-32/MPEG-2
update (initial value `ffffffff`, polynomial `04c11db7`, no final XOR). Its
input is the case-preserving ASCII string `Guest%s`, where `%s` is the exact
32-character persistent configuration text before that text is decoded into
the sixteen-byte `persistent_client_token`. Lowercase and uppercase spellings
therefore produce different CRCs despite serializing the same token bytes.

A hidden, PID-tracked DreamDaemon validation on 2026-08-26 accepted the
non-guest control but rejected all structurally correct synthetic guest forms
with rejection reason `6`. The matrix covered Steam IDs 0, 1, 123456789, and
`u64::MAX`; CRC values 0, 1, `ffffffff`; and both CRC-32/MPEG-2 results for the
lowercase/uppercase spellings of the baseline token.

Subsequent pinned server analysis explains why the CRC variants were
indistinguishable. The exported virtual
`DungServer::AllowGuestLogin_SIO()` at RVA `0x14510` returns false
unconditionally. `DungClientServer::AllowGuestLogin_SIO()` at RVA `0x8a5b0`
delegates through its owning server's virtual slot, so guest acceptance is a
server policy decision outside the packet codec. The target probe daemon took
this policy rejection before any trial CRC could distinguish itself.

An allowed guest is still not authenticated by the CRC alone. The server-side
connection path beginning at VA `0x101b4dc0` consumes world authentication
material, invokes a separate validation pipeline, and only advances state on
success. Its guest branch is marked by connection flag `0x04`; it builds two
`Guest-W...` strings, chains the same CRC routine over server-held material,
and stores the result before continuing the hub/certificate exchange. Failure
changes connection state and terminates the path. These inputs are not present
in `0x001a`, so they cannot be synthesized from the phase-one body alone.

The public codec exposes this distinction as
`ClientPhaseOneAuthorization5161687`: ordinary forms are structurally
complete, while guest forms require separate server authorization. Evidence
is stored under `captures/guest-phase-one-516.1687`.

A second headless policy pass compared `client.authenticate=0` with
`client.authenticate=1`. The same strict guest body was rejected as `06 00`
under both policies, while the ordinary control remained accepted. This
matches the static virtual dispatch: `authenticate` controls hub certification
after connection admission; it does not override `AllowGuestLogin_SIO()`.
The `guest-login` text present in `dreamdaemon.exe` is not a supported daemon
command-line option (passing it prevents startup) and occurs in launcher-side
string context. Stock command-line DreamDaemon therefore has no demonstrated
headless switch for this policy. The sanitized follow-up and tracked PIDs are
retained in `captures/guest-phase-one-516.1687/policy-followup.json`. An
independent 300-second idle control is retained in
`captures/official-516.1687-idle-300s.evidence.json.txt`.

The typed `ClientPhaseOneForm5161687` codec models `NonGuest` and
`GuestExtended { steam_account_id, identity_crc }`. Its decoder removes the extension and
then validates the exact common 50-byte layout and guest selector. It rejects
missing delimiters, a different provider, leading zeroes, non-digits, decimal
overflow, wrong selector, trailing bytes, and partial extended bodies. Golden
tests synthesize the exact static serializer output; this is explicitly
static evidence rather than a capture claim.

The exact array widths prevent an encoder from producing a structurally
invalid body, while decoding rejects both truncated
and overlong input. The names deliberately state only the corpus evidence:
neither opaque region has been identified as a ckey, guest marker, credential,
hardware identifier, or reconnect token.

The variable-length `0x00ef` body is
`interface_resource_id:u32le | world.hub:NUL | 00 00`. Worlds with an unset hub
therefore produce the formerly observed seven-byte form. Controlled custom
DMFs use the exact compiler resource id later listed for the interface resource
and repeat the caller-supplied hub string. Ordinary non-interface resources do
not change the `0xffffffff` no-interface sentinel.

The client acknowledgements `0x00b7` and `0x0019` are transition signals, not
empty-only packets. Ordinary retained sessions use the canonical empty body,
while controlled rejection-matrix probes show that the correct packet types
accept one-byte and 256-byte bodies. Pinned receiver data flow advances phase
without reading, hashing, comparing, or copying an inner field first: these are
ignored extensions, not flags. The codecs name that distinction explicitly,
round-trip the ignored bytes, provide empty canonical encoders, and apply a
4096-byte default extension bound. No version-gated payload consumer was found.

Adding zero versus one registered verb did not change either phase packet;
verbs are installed later through individual `0x0011` packets. Across these
fixtures `0x00c8`, `0x008d`, `0x0071`, and `0x00cd` remained stable and retained
their existing ordering.

The typed feature-word view names only the three independently varied bits:
custom input (`0x0200`), custom Click (`0x0004`), and authentication disabled
(`0x8000`). All remaining bits stay lossless through `unknown_bits()`.

Static receiver ordering and every retained transcript establish a barrier
sequence: `0x003b` phase two, `0x00ef` phase three, cache negotiation ending at
empty `0x00cd`, later empty `0x008d` bootstrap control, and empty `0x0018`
completion. `InitializationControlState` validates that order transactionally.
The names describe proven ordering and do not claim narrower internal engine
side effects.

## World icon dimensions (`0x00c8`)

The six-byte body is `width:u16le | height:u16le | control:u16le`. The default icon size
emitted `20 00 20 00 00 00`; setting `world.icon_size = 64` changed only those
dimensions to `40 00 40 00 00 00`. Map dimensions and `world.view` did not
affect this packet.

Pinned receiver `0x1003e8cb` stores width and height independently and passes
both to `setIconSize`; non-square values are therefore structurally supported.
Each zero dimension is independently normalized to 32. The full `u16` range is
accepted without a receiver-side upper clamp. The final word is not reserved:
bit 15 disables native icons, while the low 15 bits select a layout mode. Modes
1 and 2 use effective width for both the render stride and maximum extent;
mode 0 uses height as the stride and `max(width,height)` as the extent. Other
low-15-bit values follow mode 0's arithmetic but remain distinct lossless
unknown selectors. The API exposes `HeightStride`, the two separately named
width-stride selectors, and `Unknown(u16)`. It also exposes native-icon
`Enabled`/`Disabled` independently and provides a checked constructor which
prevents an `Unknown` value from aliasing modes 0/1/2 or spilling into bit 15.
`IconDimensionState` retains both semantic controls and the normalized sizes
without altering the original wire values.
### View-center and mob controls (`0x0038`, `0x0071`)

The pinned client dispatch maps `0x0038` to the handler at `0x10040c7f`. It
always reads a `u32le` MapIcon/appearance reference into the global view-center
appearance slot. If bytes remain, it reads exactly four `i16le` values into
adjacent pixel-bound globals; those values are subsequently added/subtracted
when constructing the view-center pixel bounds. Thus the accepted forms are
exactly 4 and 12 bytes. Captures use the 12-byte form with reference 2 and zero
bounds. Replacing the reference releases the old MapIcon and invalidates map
and render state. Edge names remain intentionally neutral because static use
proves signed bound adjustments but not their public ordering.

Selector `0x0071` dispatches to `0x1003ecd5`, reads exactly one `u32le`, and
passes it to `0x10016670`. That routine stores it as the player Cid returned by
the client's `GetPlayerCid` path, updates dependent map state, and marks the
view dirty. All retained initialization captures carry reference zero. The
typed API calls this the client mob reference while preserving the full 32-bit
value; sentinel behavior other than the observed zero remains unassigned.
