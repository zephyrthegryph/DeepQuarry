# BYOND 516.1687 server UI packet notes

These layouts come from `ui_output_probe`, using the GUI-free synthetic client
against a hidden stock 516.1687 DreamDaemon.

| Type | Operation | Capture-backed body |
| --- | --- | --- |
| `0x00a7` | targeted `output()` | `text:NUL | control:NUL` |
| `0x0084` | `browse()` create/update/close | `html:NUL | options:NUL | operation:u8`; create and update use zero, close uses empty HTML and one |
| `0x00a8` | `winset()` | `control:NUL | parameter_text:NUL` |
| `0x006d` | sound play/update/stop | `resource_index:u16le | flags:u32le | channel:u8 | volume_wire:u8 | trailing:u8` |
| `0x00af` | interface/skin definition | `raw_dmf_bytes | 00 00 00 00` |

The browser codec classifies operation zero as install/update and operation one
with empty HTML as close. Typed constructors now emit those two canonical
forms. Operation one with non-empty HTML is retained as `CloseWithContent` but
is rejected transactionally by the state tracker rather than silently deleting
a window. Other operation bytes remain lossless and explicitly unknown.

An offline audit of the pinned 516.1687 Dream Seeker receiver found no further
operation branch associated with the final byte. In particular, cache, file,
window sizing, and close permission remain keys in the options string rather
than operation values. No refresh, navigation, show, or cache-invalidation
operation number is therefore assigned without a differential fixture.

The option field is semicolon-delimited `key=value` data. The conservative
typed view recognizes `window` (the browser/control target), `size=WxH`,
`can_close`, `cache`, and `file`; duplicate fields remain ordered and unknown or
malformed fields retain their exact key/value byte slices. `file` is the
receiver-visible cached filename option, while resource/query references in
HTML remain HTML bytes rather than being reinterpreted as packet-level resource
registrations. Boolean values are promoted only for the observed conventional
`0`/`1` and `false`/`true` spellings.

`BrowserStateTracker` models install/update and close per client and per
`window=` value (with an empty key for the default browser). Unknown operation
bytes fail transactionally. HTML and options remain byte strings, including
non-UTF-8 legacy HTML, and decode/encode dispatch now applies independent 4 MiB
HTML and 64 KiB option limits before retaining content.

Prompt replies use the same five-tag typed-value serializer as verb arguments,
followed by `prompt_id:u32le`. All tags are validated eagerly and a typed
encoder covers text, numeric, and the three reference-like forms. The contextual
tracker preserves nonzero tag-0 scalars for external choices, but no retained
non-null selection maps their discriminator/value to a choice-table entry;
exact all-zero tag 0 alone is proven as the null dismissal.
File chooser staging is proven to rejoin this generic serializer, but its
internal value class has not been mapped to a final wire tag; tag 4 is only
proven to be a distinct string-bearing internal class. Exact null is available
to nullable prompts. Native dialog close and programmatic cancel both become the
same exact null before packet serialization, so the API names the wire result
`NullDismissal` without inventing a cause distinction. Alert replies are
`prompt_id:u32le | button:NUL`; an empty button is the accepted dismiss/close
sentinel, although retained traffic cannot distinguish native window close
from programmatic cancellation. `UiCorrelationState` validates reply kind,
prompt id, and non-empty alert selections against the advertised buttons.

The targeted-output text includes the newline added by ordinary `<< output()`;
the retained headless `ui_output_probe` run now captures `0x00a7` payload
`"TARGET alpha\n\0probe.output\0"` and `0x00a8` payload
`"probe-control\0text=WINSET alpha;is-visible=true\0"` from a hidden official
516.1687 DreamDaemon using only the synthetic protocol client. Both are
replayed and re-encoded byte-for-byte by conformance tests.
the controlled body was `TARGET alpha\n\0probe.output\0`. The winset body was
`probe-control\0text=WINSET alpha;is-visible=true\0`. Both have byte-preserving
decoders and encoders.

Pinned receiver paths confirm that `0x00a7` is exactly two NUL-terminated byte
fields with no typed-value tag: `value | 00 | destination | 00`. Non-text DM
values are formatted server-side before emission, so the protocol does not
invent numeric/reference variants. Valid UTF-8 output is exposed as text and
legacy non-UTF-8 output remains lossless bytes.

The destination view conservatively recognizes the receiver's default target,
a control name, and `control:property`; malformed/empty property suffixes stay
an undivided control byte string. `TargetedOutputState` retains the latest value
and update count per destination without unbounded history. Dispatch and
encoding enforce independent defaults of 4 MiB for the value and 64 KiB for
the destination.

A controlled `.dmf` containing a `macro` pane and a map window changed the
otherwise four-zero `0x00af` initialization body into the complete textual DMF
followed by the same four zero bytes. This establishes that `0x00af` installs
the client-side interface, including macro bindings such as `North+REP=.north`.
It does **not** establish how the native desktop client serializes the resulting
movement command back to the server.

The four zero bytes are a fixed trailer, not a C-string terminator inferred
from the DMF text: the receiver is given the packet extent and the library
removes exactly four terminal zeroes. Empty content selects the stock/default
skin. Valid UTF-8 content is exposed as text, while non-UTF-8 content is exposed
as legacy bytes and round-trips unchanged; static analysis did not identify a
separate binary-interface discriminator. Decode and encode APIs impose a
configurable content limit (4 MiB by default) before allocation or parsing.

The resulting semantic modes are therefore exactly `Default` (zero raw-DMF
bytes) and `RawDmf` (one or more bytes); they are selected by content length,
not a wire discriminator. The terminal little-endian word is reserved rather
than a supported flags field: all retained default/custom captures contain
zero and the pinned receiver offers no evidenced non-zero branch. The strict
decoder rejects every non-zero bit. A typed encoding helper accepts
default/text/legacy-byte content while preserving the same bounded wire form.

Menu and macro `command` properties route into the client's shared command
subsystem (`ExecMacro` and command expansion). Dot commands such as `.north`,
`.winset`, `.output`, and `.browser` are interface actions, not new outer wire
packet kinds. The pinned receiver provides no evidence for a separate
menu/macro acknowledgement or `winget` response selector, so the protocol API
deliberately does not synthesize one.

For historical context only, BYOND 509's publicly shipped WebClient JavaScript
uses C→S selector `0x00d7` for mouse events. Its body begins with zero, an event
byte, mouse flags, and an atom id before coordinates and NUL-terminated panel,
control, and parameter strings. That is not treated as a 516 desktop layout:
other WebClient-only selectors have already been rejected by the 516 desktop
server, so no codec or speculative native probe was added.

The fixture's `Stat()` also emitted a 62-byte `0x006a` form beginning `0f 01`
before final initialization. It contains the visible strings `Probe Panel`,
`Label`, and `STAT alpha`, but `0x006a` is a broader packet family also used for
cache and map/view state. Later differentials and static tracing established
the stat row boundaries and five value tags; only the internal bytes of
reference tags `01` and `03` remain opaque. A two-row fixture expanded it to 82 bytes and changed
the little-endian word at offset 38 from one to two, proving that field is the
row count. A two-panel fixture proves a `panel_count:u16le`
at offset 13 followed by that many NUL-terminated panel names, an eleven-byte
control region, then `row_count:u16le` and row data. This envelope is typed.
Within rows, text begins with value tag `0x06`, number 42 begins with tag
`0x2a` plus IEEE-754 `f32le(42)`, and null begins with tag `0x00`.
An atom reference uses a longer tag-`0x03` value whose internal reference
fields remain provisional. Only the currently selected/default first panel's
rows were sent; the second panel name was advertised without its rows, implying
a client StatPanel selection message is needed to request them.

Repeated-value and live-delta probes establish row boundaries as
`label:NUL | typed_value | row_index:u16le`, followed by a deletion count and
its indexed deletion words.
Supported row values are null (`00`), text (`06 text:NUL`), number
(`2a f32le`), and the two observed fixed-width reference forms (tag `01` plus
eight opaque bytes; tag `03` plus ten opaque bytes). Row indexes were sequential
`0..6`; changing a numeric value addressed the same index. That change emitted a
22-byte delta beginning `00 01 01 00`, containing only row `Number A`, its new
`f32le(84)`, row id zero, and the trailer. Replacing one row emitted a separate
25-byte delta. Renaming the panel emitted a 141-byte refresh beginning
`06 01 01 00`, with the new panel name and all seven rows but without the
initial snapshot's full prefix. Delta envelope opcodes are retained as
capture-backed classifications; their leading control fields are not yet
assigned broader semantics.

The generated 45-byte, one-sample PCM WAV isolates sound without external
assets. Playback on channel 7, `repeat=1`, volume 42 emitted
`00 00 00 00 01 00 07 6b 00`; replay without repeat at volume 10 emitted
`00 00 00 00 00 00 07 1a 00`; stopping channel 7 emitted
`ff ff 00 00 00 00 07 ff 00`. This proves the resource-index stop sentinel,
repeat flag `0x00010000`, channel byte, and wire volume positions. The two
volumes map from DM's 0–100 scale to approximately 0–255 (`42 -> 107`,
`10 -> 26`). A controlled `wait=1` differential keeps the terminal byte zero
and sets base flag `0x01000000`; the terminal byte is therefore retained as a
zero invariant rather than misnamed as wait.

Setting pan, frequency, or priority extends the packet from 9 to 19 bytes with
`01 | pan_wire:u8 | reserved:u8 | frequency:f32le | priority:u8 |
status:u8 | environment:u8`.
The reserved byte was zero in all samples. Controlled
single-variable samples gave pan `-50 -> 0x41`, neutral pan `0x80`, frequency
`16000 -> f32le(16000)`, and priority `200 -> u8(200)`. Assignment-based
MUTE/PAUSED/STREAM/UPDATE differentials change only `status` to `1/2/4/16`.
The pan mapping is
approximately DM's -100..100 range scaled to 0..255. The extension marker and
environment default is `0xff`; setting environment 5 changes only the final
byte to `05`. Other marker semantics remain provisional.

The protocol API exposes repeat and wait as `SOUND_FLAG_REPEAT` and
`SOUND_FLAG_WAIT`, classifies `resource_index=0xffff` as `Stop`, and provides
lossless access to the extension's IEEE-754 frequency. Volume conversion is
exposed only as an explicitly approximate inverse of the observed 0..255
scaling. No unobserved flag or marker meaning is assigned.

The higher-level API now preserves all flag bits through `SoundFlags`, while
identifying the proven repeat/wait bits, and classifies zero frequency and
`0xff` environment as their captured defaults. It also classifies pan byte
`0x80` as centered while preserving every other encoded position, exposes the
captured priority and status bytes directly, and provides an explicitly approximate
inverse pan scale. `SoundVolume::from_dm` uses the
nearest-integer `DM * 255 / 100` mapping, reproducing both controlled values.
The validated encoder accepts the exact 9/19/26-byte families and rejects
invalid terminal bytes, extension markers, reserved bytes,
and stop-form invariants; the lossless
encoder remains available for decoded exploratory forms.

The earlier constructor-expression high-flags probe normalized its status
forms to a stop and was inconclusive. The assignment-based full matrix maps all
four status constants and exposes a distinct 26-byte spatial family:
`base | 02 | x:f32le | y:f32le | z:f32le | falloff:f32le`. For source
`x=1,y=-2,z=3`, those fields were exactly `1.0,-2.0,3.0,1.0`. A follow-up
single-field matrix changed only the fourth float for `falloff=0.25` and `2.5`,
proving its exact identity. The same matrix proves repeat+wait flags compose
and MUTE+UPDATE produces status byte `0x11`.
Exact frames are retained in
`captures/headless-sound-full-516.1687/matrix.evidence.json.txt`.
Falloff and composition frames are retained in
`captures/headless-sound-spatial-followup-516.1687/matrix.evidence.json.txt`.

Pinned `byondcore.dll` embeds the target's complete DM declaration for
`/sound`: `file, repeat, wait, channel, frequency, pan, volume, priority,
status, environment, echo, x, y, z, falloff, offset, pitch, params, len, atom,
transform`. It explicitly initializes `falloff = 1`. Repeat and wait are the
only documented boolean playback fields feeding the mapped base flag word;
the status constants occupy their independently proven extension byte.
Consequently other base bits remain losslessly reserved, not missing known DM
status mappings.

OpenDream's standard definitions corroborate the captured DM-language status
constants. The API maps them to the properties status byte—not the base flag
word—and exposes typed marker-two spatial float accessors while preserving raw
IEEE-754 bits. Channel behavior remains conservative even though serialization
is exact.

A stateful channel tracker distinguishes a first play, a command colliding with
an occupied channel, a stop of an occupied channel, and a stop of a vacant
channel. It intentionally calls the collision `Occupied`: the packet contains
a complete sound command in both cases, and retained traffic alone cannot
prove whether the pinned client internally restarts, replaces, or mutates its
FMOD voice.

Offline inspection of pinned `dreamseeker.exe` confirms that its audio backend
dynamically imports FMOD Ex operations for `playSound`, channel `stop`,
`setVolume`, `setFrequency`, `setPan`, `setPriority`, `setPosition`, channel
reverb properties, and 3D attributes. This corroborates the roles of the
isolated properties and spatial extension values.

## Stat and interface API boundary

The pinned receiver and retained differentials expose exactly five row-value
forms. Their complete bounded wire grammar is:

| Tag | Body | Supported semantic name |
| ---: | --- | --- |
| `00` | none | null |
| `06` | `bytes:NUL` | display text |
| `2a` | `u32le` | IEEE-754 `f32` bits |
| `01` | 8 bytes | reference type 1 (fields still opaque) |
| `03` | 10 bytes | reference type 3 (fields still opaque) |

Every row then ends in `row_index:u16le`; the complete addition sequence is
followed by `deletion_count:u16le` and that many `row_index:u16le` words.
Unknown tags, truncated fixed-width values, missing NUL terminators, count
mismatches, invalid row indexes, and bytes after the deletion list are rejected.
The two reference widths are proven, but assigning atom class/index meanings
to their internal bytes is not yet defensible.
Panel, addition, and deletion counts are all `u16le`, giving a structural
maximum of 65,535 entries each; allocation is additionally bounded by the
already length-bounded outer packet and minimum per-record size checks.

Static receiver tracing at `0x10044de0..0x10045066` maps the leading flag byte:
bit `01` clears the current rows and supplies the stat identity, bit `02`
replaces the panel-name array, bit `04` changes the selected panel, and bit
`08` supplies the stat location identity. In target versions the next byte is
a generation. `DSStat::StartStatUpdate` (`0x10087700`) accepts generation zero
as a reset to one, accepts the current nonzero generation, and ignores a stale
nonzero generation. The flag-zero delta is therefore exactly
`00 | generation:u8 | addition_count:u16le | rows... |
deletion_count:u16le | deleted_indexes:u16le...`.

`StatUpdateFlags` exposes all four proven flag bits while retaining unknown
high bits, and `StatPanelUpdate::generation()` replaces raw prefix indexing.
The constructed full-snapshot encoder requires the target `0f 01`
flags/generation profile, so it cannot emit a packet the strict snapshot
decoder would reject. The lower-level lossless envelope encoder remains for
retained exploratory forms.

Panel names retain packet order. A bit-1 clear followed by additions is the
full row snapshot; zero panels in a bit-2 replacement calls
`FreeStatPanels`. Incremental additions replace or append by row index.
`DSStat::DelStat` (`0x10086c40`) removes an indexed row and shifts every later
24-byte row record down, proving both removal and reordering behavior. All
state application is transactional in the protocol API.

The protocol API provides checked typed snapshot, flag-zero delta, and `06 01`
refresh encoders,
strictly dispatches the retained 22-byte `Number A = 84` delta, and exposes an
owned `StatPanelState` view of labels, values, row indexes, ordering, panels,
and generation. Static receiver order proves the `06 01` refresh grammar as
`flags:u8 | generation:u8 | panel_count:u16le | panel_names:NUL... |
selected_panel:u16le | addition_count:u16le | rows... |
deletion_count:u16le | deleted_indexes:u16le...`. The receiver replaces the
panel list, generation-gates the update, selects the supplied panel, applies
the shared typed additions/deletions, and refreshes the display. The codec and
state tracker apply this operation transactionally, so a stale generation
cannot partially replace panels or selection.

The same static trace closes the panel-selection reply omitted above.
`DSStat::SetCurStatPanel` increments a nonzero generation and calls the builder
at `0x10041fe0`, which emits client selector `0x006b` with selected panel index,
generation byte, and panel name. This is a distinct client selection message,
not another `0x006a` server update. Its strict `StatPanelSelection` codec is
bounded by the remaining payload, routed as client `0x006b`, and covered by
golden and truncation tests. Invalid index/name policy inside DreamDaemon
remains an evidence gap rather than a wire-layout gap.

The `winset()` receiver consumes semicolon-separated `property=value`
assignments, with semicolons inside double-quoted values excluded from splitting
and backslash escaping the following byte. The parser exposes raw assignment
and raw value slices alongside the decoded value, detects unterminated quotes,
dangling escapes, missing `=`, and empty properties, and accepts an empty value
as the receiver's reset/clear form. The enclosing packet always retains its
original parameter bytes.

With a non-empty outer control, every property applies to that control. With an
empty outer control, the receiver form qualifies each property as
`control.property`; the state tracker splits at the last dot so control ids may
themselves contain dots. Parsing and multi-assignment state application are
transactional. Independent defaults limit controls to 64 KiB and parameter
text to 1 MiB; an entirely empty parameter field is a valid no-op.

Targeted output remains exactly two
binary-safe NUL-terminated fields: output bytes and destination control.
Neither receiver/static references nor retained traffic identify a distinct
client-to-server `winget` response packet. The `byond://winget?` string belongs
to the local URL/command path, so no speculative selector is assigned.
